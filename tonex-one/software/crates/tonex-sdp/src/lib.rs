//! Native USB HID FastSDP RAM bootloader for the ToneX One (no UI: the app's firmware view drives
//! it from `app/src/sdp.rs`).
//!
//! Speaks NXP i.MX RT106x Serial Download Protocol (VID 0x1FC9, PID 0x0135) with zero external
//! tools: the commands live once in `protocol.rs`, over a per-OS HID transport in `transport/`
//! (Windows hid.dll, Linux hidraw, macOS IOKit, Android USB host through `openrig-usb`).
//!
//! SAFETY: Only ever uploads to volatile OCRAM (`0x2022_0000` & `0x2027_D000`) and jumps.
//! Zero QSPI flash or OTP fuse writes!

mod protocol;
mod transport;

use anyhow::{bail, Result};
use protocol::Sdp;
use std::time::{Duration, Instant};

pub const SDP_VID: u16 = 0x1FC9;
pub const SDP_PID: u16 = 0x0135;

pub const FW_BASE_ADDR: u32 = 0x2022_0000;
pub const NAMB_ADDR: u32 = 0x2027_D000;
/// OCRAM image must stay inside this window (fw link_fw.ld; v1.3.53+ uses its whole 136 KB flash
/// slot). Past it is the USB DMA region.
const OCRAM_IMAGE_MAX: usize = 0x2_2000;
pub const BUNDLED_FW_VER: (u8, u8, u8) = (1, 3, 73);
pub const BUNDLED_FW_VERSION: &str = "v1.3.73";

/// Supported IK Multimedia i.MX RT1061 hardware targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PedalModel {
    /// Compact single-footswitch ToneX One (16 MB SDRAM, RAM + Flash install).
    #[default]
    ToneXOne,
    /// Full-size TONEX Pedal (`ik129`: 32 MB SDRAM, 3 footswitches A/B/C, 5 knobs, 3 encoders,
    /// 8-char 14-segment display via `ik125` MIMXRT1011, 5-pin DIN MIDI IN; strictly RAM-only).
    TonexPedal,
}

impl PedalModel {
    pub fn label(self) -> &'static str {
        match self {
            Self::ToneXOne => "ToneX One",
            Self::TonexPedal => "TONEX Pedal",
        }
    }

    pub fn is_ram_only(self) -> bool {
        matches!(self, Self::TonexPedal)
    }

    pub fn sdram_mb(self) -> u32 {
        match self {
            Self::ToneXOne => 16,
            Self::TonexPedal => 32,
        }
    }

    pub fn usb_port_name(self) -> &'static str {
        match self {
            Self::ToneXOne => "USB-C",
            Self::TonexPedal => "USB-B",
        }
    }

    pub fn sdp_enter_instructions(self) -> &'static str {
        match self {
            Self::ToneXOne => {
                "Unplug USB-C, press and hold the stomp footswitch, plug USB-C back in, release the footswitch once the ALT light turns blue, then try again."
            }
            Self::TonexPedal => {
                "Unplug 9V DC power, press and hold Footswitch B (middle), plug 9V DC back in (with USB-B connected), then release Footswitch B and try again."
            }
        }
    }

    pub fn fw_bin(self) -> &'static [u8] {
        match self {
            Self::ToneXOne => BUNDLED_FW_BIN,
            Self::TonexPedal => BUNDLED_IK129_FW_BIN,
        }
    }

    pub fn cold_bin(self) -> &'static [u8] {
        match self {
            Self::ToneXOne => BUNDLED_COLD_BIN,
            Self::TonexPedal => BUNDLED_IK129_COLD_BIN,
        }
    }
}

/// Compiled ToneX One Open Firmware binary (`nam-a2/fw/build/tonex_nam_a2.bin`) bundled in RAM.
pub const BUNDLED_FW_BIN: &[u8] = include_bytes!("../../../assets/firmware/tonex_nam_a2.bin");
/// SDRAM cold-code blob (`nam-a2/fw/build/tonex_nam_a2.cold.bin`), staged in OCRAM on RAM boot
/// and written to QSPI `0x2_8000` on Step 3 install so cold flash boots load it directly via AHB.
pub const BUNDLED_COLD_BIN: &[u8] = include_bytes!("../../../assets/firmware/tonex_nam_a2.cold.bin");
/// Compiled full-size TONEX Pedal (`ik129`) RAM-only firmware binary (`nam-a2/fw/build_ik129/ik129.bin`).
pub const BUNDLED_IK129_FW_BIN: &[u8] = include_bytes!("../../../assets/firmware/ik129.bin");
/// Full-size TONEX Pedal (`ik129`) SDRAM cold-code blob (`nam-a2/fw/build_ik129/ik129.cold.bin`).
pub const BUNDLED_IK129_COLD_BIN: &[u8] = include_bytes!("../../../assets/firmware/ik129.cold.bin");
/// Default NAM A2-Lite capture weights loaded into OCRAM alongside the firmware.
pub const BUNDLED_NAMB_BIN: &[u8] = include_bytes!("../../../assets/firmware/a2lite.namb");
/// NXP i.MX RT1061 XIP ARM Thumb RAM-copy boot stub (`nam-a2/fw/build/boot_stub.bin`).
pub const BUNDLED_BOOT_STUB: &[u8] = include_bytes!("../../../assets/firmware/boot_stub.bin");

/// How long a RAM boot waits for the user to answer the OS's USB permission prompt (Android: the
/// loader is a new USB device each time the pedal enters it). Desktop OSes never prompt.
pub const PERMISSION_WAIT: Duration = Duration::from_secs(60);

/// Builds the 256-byte-aligned NXP i.MX RT IVT + Boot Data + firmware image (identical to `build_and_boot.py`).
fn build_ivt(code: &[u8]) -> Vec<u8> {
    let sz = (0x40 + code.len()).div_ceil(0x100) * 0x100;
    let mut img = vec![0u8; sz];
    let ivt: [u32; 8] = [
        0x4020_00D1,
        FW_BASE_ADDR + 0x41,
        0,
        0,
        FW_BASE_ADDR + 0x20,
        FW_BASE_ADDR,
        0,
        0,
    ];
    for (i, &w) in ivt.iter().enumerate() {
        img[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    let boot_data: [u32; 3] = [FW_BASE_ADDR, sz as u32, 0];
    for (i, &w) in boot_data.iter().enumerate() {
        let off = 0x20 + i * 4;
        img[off..off + 4].copy_from_slice(&w.to_le_bytes());
    }
    img[0x40..0x40 + code.len()].copy_from_slice(code);
    img
}

/// Checks if a ToneX One in NXP SDP Loader Mode (`VID 1FC9:PID 0135`) is currently plugged in.
pub fn is_sdp_present() -> bool {
    transport::is_present()
}

/// Whether the loader is plugged in but the OS is waiting for the user to allow this app to use it
/// (Android's USB permission prompt). Always false on desktop.
pub fn is_waiting_for_permission() -> bool {
    transport::waiting_for_permission()
}

/// What the loader said when asked for its status, without writing anything.
#[derive(Debug, Clone)]
pub struct LoaderInfo {
    /// The HAB status word (`0x56787856` on open chips).
    pub hab: u32,
    /// How the transport reached it (Android: interface, endpoints, report sizes; empty elsewhere).
    pub transport: String,
}

/// Opens the loader (waiting up to `timeout`, longer while a permission prompt is up) and reads
/// its HAB status. Writes nothing to the pedal: the loader stays waiting for a download.
pub fn read_loader_status(timeout: Duration, on_progress: &dyn Fn(f32, &str)) -> Result<LoaderInfo> {
    let mut dev = open_loader(PedalModel::ToneXOne, timeout, on_progress)?;
    let hab = dev.read_status()?;
    Ok(LoaderInfo { hab, transport: dev.describe() })
}

/// Waits up to `timeout` for the SDP loader and opens it. While the OS waits for the user to allow
/// the app (Android), the wait extends to [`PERMISSION_WAIT`].
fn open_loader(
    model: PedalModel,
    timeout: Duration,
    on_progress: &dyn Fn(f32, &str),
) -> Result<Sdp<transport::HidSdp>> {
    let mut deadline = Instant::now() + timeout;
    let mut asked = false;
    loop {
        match transport::open() {
            Some(Ok(d)) => return Ok(Sdp::new(d)),
            Some(Err(_)) if transport::waiting_for_permission() => {
                if !asked {
                    asked = true;
                    deadline = deadline.max(Instant::now() + PERMISSION_WAIT);
                    on_progress(
                        0.05,
                        &format!("Allow OpenRig to use the {} loader in the USB prompt…", model.label()),
                    );
                }
                if Instant::now() >= deadline {
                    bail!(
                        "No USB permission for the {} loader (1FC9:0135): the prompt wasn't answered.\n\
                         Click Step 1 again and tap OK in the prompt. Tick \"Always open\" to skip it next time.",
                        model.label()
                    );
                }
            }
            Some(Err(_)) if Instant::now() < deadline => {}
            Some(Err(e)) => return Err(e),
            None => {}
        }
        if Instant::now() >= deadline {
            bail!(
                "{} not detected in SDP Loader mode (VID 1FC9:0135).\n{}",
                model.label(),
                model.sdp_enter_instructions()
            );
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

/// Opens SDP (waiting up to `timeout`), uploads `a2lite.namb` + IVT-wrapped `fw_bin` to OCRAM,
/// and jumps to `FW_BASE_ADDR`. Returns the HAB status word (`0x56787856` on open chips).
pub fn boot_ram_firmware_with_timeout(
    fw_bin: &[u8],
    namb_bin: &[u8],
    timeout: Duration,
    on_progress: &dyn Fn(f32, &str),
) -> Result<u32> {
    boot_ram_firmware_with_cold(
        PedalModel::ToneXOne,
        fw_bin,
        BUNDLED_COLD_BIN,
        namb_bin,
        timeout,
        on_progress,
    )
}

/// Boots the bundled RAM-only OpenRig firmware for `model` (`ToneXOne` or `TonexPedal`).
pub fn boot_ram_firmware_for_model(
    model: PedalModel,
    timeout: Duration,
    on_progress: &dyn Fn(f32, &str),
) -> Result<u32> {
    boot_ram_firmware_with_cold(
        model,
        model.fw_bin(),
        model.cold_bin(),
        BUNDLED_NAMB_BIN,
        timeout,
        on_progress,
    )
}

fn boot_ram_firmware_with_cold(
    model: PedalModel,
    fw_bin: &[u8],
    cold_bin: &[u8],
    namb_bin: &[u8],
    timeout: Duration,
    on_progress: &dyn Fn(f32, &str),
) -> Result<u32> {
    let mut dev = open_loader(model, timeout, on_progress)?;

    on_progress(
        0.08,
        &format!("Connected to {} NXP SDP loader — reading HAB status…", model.label()),
    );
    let hab = dev.read_status()?;

    let img = build_ivt(fw_bin);
    if img.len() > OCRAM_IMAGE_MAX {
        bail!(
            "Refusing RAM boot: {} firmware image is {} bytes and the OCRAM slot is {OCRAM_IMAGE_MAX}.",
            model.label(),
            img.len()
        );
    }
    if !cold_bin.is_empty() {
        // The RAM-boot staging area 0x2026_0000..0x2027_D000 (the firmware's COLD_STAGING_MAX).
        if cold_bin.len() > 0x1_D000 {
            bail!(
                "{} cold blob ({} B) exceeds the 116 KB RAM-boot staging area.",
                model.label(),
                cold_bin.len()
            );
        }
        if fw_bin.windows(cold_bin.len()).any(|w| w == cold_bin) {
            bail!("Refusing RAM boot: the cold-code bytes are still inside the OCRAM image.");
        }
        // Park in OCRAM staging (0x2026_0000). The firmware copies it into SDRAM after SEMC init.
        on_progress(0.10, "Parking SDRAM cold code in RAM staging…");
        dev.write_file(0x2026_0000, cold_bin, |_| {})?;
    }
    let total_bytes = (namb_bin.len() + img.len()).max(1) as f32;

    on_progress(0.12, &format!("Uploading default NAM weights ({} B) to RAM…", namb_bin.len()));
    dev.write_file(NAMB_ADDR, namb_bin, |sent| {
        let frac = 0.12 + 0.10 * (sent as f32 / namb_bin.len().max(1) as f32);
        on_progress(frac, "Uploading default NAM weights to RAM…");
    })?;

    on_progress(
        0.22,
        &format!(
            "Uploading {} Open Firmware {BUNDLED_FW_VERSION} ({} KB) to RAM…",
            model.label(),
            img.len() / 1024
        ),
    );
    dev.write_file(FW_BASE_ADDR, &img, |sent| {
        let frac = 0.22 + 0.72 * ((namb_bin.len() + sent) as f32 / total_bytes);
        on_progress(
            frac.min(0.95),
            &format!(
                "Uploading {} Open Firmware {BUNDLED_FW_VERSION} to RAM ({}/{} KB)…",
                model.label(),
                sent / 1024,
                img.len() / 1024
            ),
        );
    })?;

    if !cold_bin.is_empty() {
        dev.write_file(0x2027_C020, &0x444C_4F43u32.to_le_bytes(), |_| {})?;
    }
    on_progress(
        0.97,
        &format!("Jumping to {} Open Firmware in RAM (zero flash writes)…", model.label()),
    );
    dev.jump_and_run(FW_BASE_ADDR)?;
    drop(dev);
    std::thread::sleep(Duration::from_millis(600));
    Ok(hab)
}

#[cfg(test)]
mod bundled_version_tests {
    use super::*;

    /// The version checks (Upgrade / Reinstall, "newer than this app") use the tuple, the labels the
    /// string: bumping one without the other offered no upgrade in v1.4.1.
    #[test]
    fn bundled_version_string_matches_tuple() {
        let (maj, min, pat) = BUNDLED_FW_VER;
        assert_eq!(BUNDLED_FW_VERSION, format!("v{maj}.{min}.{pat}"));
    }

    #[test]
    fn bundled_ik129_images_fit_ocram_staging() {
        let img = build_ivt(BUNDLED_IK129_FW_BIN);
        assert!(img.len() <= OCRAM_IMAGE_MAX, "ik129 OCRAM image too large: {}", img.len());
        assert!(!BUNDLED_IK129_COLD_BIN.is_empty());
        assert!(
            BUNDLED_IK129_COLD_BIN.len() <= 0x1_C020,
            "ik129 cold blob ({}) must stay below COLD_PRELOAD_FLAG at 0x2027_C020",
            BUNDLED_IK129_COLD_BIN.len()
        );
        assert!(PedalModel::TonexPedal.is_ram_only());
        assert!(!PedalModel::ToneXOne.is_ram_only());
        assert_eq!(PedalModel::TonexPedal.sdram_mb(), 32);
    }
}
