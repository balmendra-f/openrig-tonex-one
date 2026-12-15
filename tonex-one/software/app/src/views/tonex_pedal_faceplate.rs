//! Interactive visual faceplate for the full-size IK Multimedia TONEX Pedal (`ik129`).
//!
//! Mirrors the physical `ik125` (MIMXRT1011) front panel layout and live firmware behavior
//! (`nam-a2/fw/ik125_panel_ik129.c`):
//! - Top row: `MODEL` push-encoder · 8-character 14-segment display · `PRESET` push-encoder
//!   + `AMP`, `ALT`, `CAB` backlit word indicators
//! - Middle row: `PARAMETER` push-encoder + 5 physical rotary knobs (`GAIN`, `BASS`, `MID`,
//!   `TREBLE`, `VOLUME`) with Main / `ALT` / Looper layers
//! - Bottom row: Bank selector (`A+B` / `B+C`, 6 banks × 3 slots) + 3 chrome stomp footswitches
//!   (`A`, `B`, `C`) with glowing RGB LED rings

use crate::intent::Intent;
use crate::theme;
use crate::tonex::{TonexIntent, TonexManager, TonexSelection};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind};
use pod_midi::router::TonexAction;
use pod_midi::tonex::{
    fx_effective_block, CC_BASS, CC_GAIN, CC_INPUT_TRIM, CC_MID, CC_PB_FOCUS, CC_STOMP_MODE, CC_TREBLE, CC_TUNER,
    CC_VOLUME, FX_ACOUSTIC, FX_CAB1, FX_CAB2, FX_COMP, FX_DELAY, FX_DRIVE, FX_DRIVE2, FX_DYNEQ, FX_EQ, FX_FEEDBACK,
    FX_FILTER, FX_FREEZE, FX_GATE, FX_MOD, FX_MOD2, FX_NAM1, FX_NAM2, FX_NUM_BLOCKS, FX_PITCH, FX_REVERB, NUM_SLOTS,
};

const NUM_BANKS: u8 = 6; // 16 slots across 6 banks of 3 (bank 6 = slot 16)

/// Exact 8-color RGB palette matching `k_palette_rgb` in `ik125_panel_ik129.c`.
const IK125_PALETTE: [Color32; 8] = [
    Color32::from_rgb(30, 235, 70),  // 0: Green
    Color32::from_rgb(45, 130, 255), // 1: Blue
    Color32::from_rgb(245, 55, 55),  // 2: Red
    Color32::from_rgb(255, 185, 25), // 3: Yellow
    Color32::from_rgb(35, 220, 255), // 4: Cyan
    Color32::from_rgb(190, 55, 255), // 5: Purple
    Color32::from_rgb(240, 244, 250), // 6: White
    Color32::from_rgb(35, 38, 46),   // 7: Off
];

const CHASSIS_BG: Color32 = Color32::from_rgb(16, 18, 24);
const CHASSIS_INNER: Color32 = Color32::from_rgb(22, 25, 33);
const CHASSIS_EDGE: Color32 = Color32::from_rgb(48, 54, 68);
const DISPLAY_BG: Color32 = Color32::from_rgb(6, 7, 10);
const DISPLAY_EDGE: Color32 = Color32::from_rgb(40, 45, 58);
const CYAN: Color32 = Color32::from_rgb(65, 215, 235);
const MAGENTA: Color32 = Color32::from_rgb(245, 70, 195);

const NOTE_NAMES: [&str; 12] = ["C ", "C#", "D ", "D#", "E ", "F ", "F#", "G ", "G#", "A ", "A#", "B "];

/// Renders the interactive full-size TONEX Pedal faceplate inside the rig editor.
pub fn show(ui: &mut egui::Ui, tonex: &mut TonexManager, out: &mut Vec<Intent>) {
    let time = ui.ctx().input(|i| i.time);
    let blink_on = ((time * 2.8) as u64) % 2 == 0;
    let looper_mode = tonex.stomp_mode == 3;
    let active_bank = tonex
        .pedal_bank_preview
        .unwrap_or(tonex.active_slot / 3)
        .min(NUM_BANKS - 1);
    let bank_previewing = tonex.pedal_bank_preview.is_some();

    // Keep animations smooth while blinking (bypass / bank preview / tuner / looper rec).
    if tonex.bypass || bank_previewing || tonex.tuner_active || looper_mode {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(180));
    }

    egui::Frame::NONE
        .fill(CHASSIS_BG)
        .stroke(Stroke::new(1.5_f32, CHASSIS_EDGE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // ── Header strip: model badge, live ik125 UART telemetry, quick mode controls ──
            show_header(ui, tonex, looper_mode, out);
            ui.add_space(8.0);

            // ── Row 1: MODEL Encoder · 8-Char 14-Segment Display (+ AMP/ALT/CAB) · PRESET Encoder ──
            show_display_row(ui, tonex, active_bank, bank_previewing, looper_mode, out);
            ui.add_space(10.0);

            // ── Row 2: PARAMETER Encoder + 5 Interactive Knobs (GAIN / BASS / MID / TREBLE / VOLUME) ──
            show_knobs_row(ui, tonex, looper_mode, out);
            ui.add_space(10.0);

            // ── Row 3: Bank Bar + 3 Chrome Stomp Footswitches (A / B / C) with RGB Rings ──
            show_footswitches_row(ui, tonex, active_bank, bank_previewing, looper_mode, blink_on, out);
        });
}

fn show_header(ui: &mut egui::Ui, tonex: &TonexManager, looper_mode: bool, out: &mut Vec<Intent>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(RichText::new("TONEX PEDAL").size(12.5).strong().color(Color32::from_rgb(235, 240, 248)));
        ui.label(RichText::new("ik129 · 32 MB SDRAM").size(10.5).monospace().color(theme::MUTED));

        if let Some(panel) = tonex.ik125_panel {
            let (badge, col) = if panel.ready {
                let err_txt = if panel.rx_crc_err > 0 || panel.rx_overruns > 0 {
                    format!(" · {} err", panel.rx_crc_err as u16 + panel.rx_overruns as u16)
                } else {
                    String::new()
                };
                (format!("ik125 LIVE{err_txt}"), theme::OK)
            } else {
                ("ik125 WAITING".into(), theme::WARN)
            };
            status_pill(ui, &badge, col).on_hover_text(format!(
                "Physical MIMXRT1011 front panel detected on LPUART{} (921.6 kbaud)\nRX frames: {} · CRC errors: {} · Overruns: {}\nKnobs mask: 0x{:02X} · RAM-only mode",
                panel.uart_idx, panel.rx_ok, panel.rx_crc_err, panel.rx_overruns, panel.knobs_valid
            ));
        } else if tonex.is_connected() {
            status_pill(ui, "VIRTUAL PANEL", CYAN)
                .on_hover_text("Connected hardware did not answer ik125 panel query (previewing TONEX Pedal layout)");
        } else {
            status_pill(ui, "OFFLINE PREVIEW", theme::MUTED)
                .on_hover_text("Hold Footswitch B + plug 9V DC, then click Firmware → Step 1 to boot TONEX Pedal in RAM");
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            ui.label(RichText::new("?").size(11.0).strong().color(theme::MUTED))
                .on_hover_text(
                    "Physical TONEX Pedal Controls (FW v1.3.68)\n\
                     • Footswitches A / B / C: Select slot in active bank (tap active = Bypass)\n\
                     • A + B chord: Bank −  ·  B + C chord: Bank + (or Stop All in Looper)\n\
                     • Hold C (1.2 s) or Hold PRESET: Chromatic Tuner  ·  Hold A: Bypass\n\
                     • MODEL encoder: Focus chain block · Push: Toggle block · Hold: Preset ↔ Looper\n\
                     • PARAMETER encoder: Edit focused param · Push: ALT layer · Hold: Next param\n\
                     • PRESET encoder: Prev/Next slot · Push: Bypass\n\
                     • 5-Pin DIN MIDI IN: PC 0–15, CC 14–49 (31,250 baud)",
                );

            let tun_col = if tonex.tuner_active { Color32::from_rgb(75, 235, 120) } else { theme::TEXT };
            if ui
                .selectable_label(tonex.tuner_active, RichText::new("Tuner").size(11.0).color(tun_col))
                .on_hover_text("Toggle onboard chromatic tuner (physical: Hold Footswitch C or PRESET encoder)")
                .clicked()
            {
                out.push(Intent::Tonex(TonexIntent::SetCc {
                    cc: CC_TUNER,
                    value: if tonex.tuner_active { 0 } else { 127 },
                }));
            }

            if ui
                .selectable_label(looper_mode, RichText::new("Looper").size(11.0).color(if looper_mode { CYAN } else { theme::TEXT }))
                .on_hover_text("Switch TONEX Pedal to 3-Track Looper mode (physical: Hold MODEL encoder)")
                .clicked()
            {
                out.push(Intent::Tonex(TonexIntent::SetCc {
                    cc: CC_STOMP_MODE,
                    value: if looper_mode { 0 } else { 100 },
                }));
            }

            if ui
                .selectable_label(!looper_mode, RichText::new("6-Bank Preset").size(11.0))
                .on_hover_text("Switch TONEX Pedal to 6-Bank A/B/C Preset mode")
                .clicked()
                && looper_mode
            {
                out.push(Intent::Tonex(TonexIntent::SetCc { cc: CC_STOMP_MODE, value: 0 }));
            }
        });
    });
}

fn show_display_row(
    ui: &mut egui::Ui,
    tonex: &mut TonexManager,
    active_bank: u8,
    bank_previewing: bool,
    looper_mode: bool,
    out: &mut Vec<Intent>,
) {
    let full_w = ui.available_width();
    let enc_w = if full_w < 540.0 { 96.0 } else { 132.0 };
    let gap = 10.0;
    let disp_w = (full_w - enc_w * 2.0 - gap * 2.0).clamp(210.0, 520.0);
    let side_pad = ((full_w - (enc_w * 2.0 + disp_w + gap * 2.0)) * 0.5).max(0.0);

    ui.horizontal(|ui| {
        if side_pad > 0.5 {
            ui.add_space(side_pad);
        }
        ui.spacing_mut().item_spacing.x = gap;

        // ── Left: MODEL Encoder ──
        let focus_blk = (tonex.pb_focus as usize).min(FX_NUM_BLOCKS - 1);
        let focus_on = tonex.fx[focus_blk].enabled;
        let focus_lbl = short_block_name(tonex, focus_blk);
        let model_pressed = tonex.ik125_panel.is_some_and(|p| (p.btns & (1 << 0)) != 0);
        let model_act = encoder_widget(
            ui,
            "ik125_enc_model",
            enc_w,
            "MODEL",
            &format!("{} {}", focus_lbl.trim(), if focus_on { "ON" } else { "OFF" }),
            if focus_on { theme::OK } else { theme::MUTED },
            model_pressed,
            "MODEL push-encoder\n• ◀ / ▶ or Scroll: Step focused block\n• Click knob: Toggle focused block ON/OFF\n• Right-click: Toggle Preset ↔ Looper mode",
        );
        match model_act {
            EncoderAction::Step(delta) => {
                let next = step_chain_block(tonex, focus_blk, delta > 0);
                out.push(Intent::Tonex(TonexIntent::SetCc { cc: CC_PB_FOCUS, value: next as u8 }));
                out.push(Intent::Tonex(TonexIntent::SelectNode(TonexSelection::Block(next))));
            }
            EncoderAction::Push => {
                out.push(Intent::Tonex(TonexIntent::SetFxEnable {
                    block: focus_blk,
                    enabled: !focus_on,
                }));
            }
            EncoderAction::AltPush => {
                out.push(Intent::Tonex(TonexIntent::SetCc {
                    cc: CC_STOMP_MODE,
                    value: if looper_mode { 0 } else { 100 },
                }));
            }
            EncoderAction::None => {}
        }

        // ── Center: 8-Char 14-Segment Display + AMP / ALT / CAB word lenses ──
        ui.allocate_ui_with_layout(
            vec2(disp_w, 86.0),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                let (disp_text, disp_col, full_tip) = format_display_text(tonex, active_bank, bank_previewing, looper_mode);
                paint_14seg_display(ui, disp_w, 46.0, &disp_text, disp_col).on_hover_text(full_tip);
                ui.add_space(6.0);
                show_word_leds(ui, tonex, disp_w, looper_mode, out);
            },
        );

        // ── Right: PRESET Encoder ──
        let preset_pressed = tonex.ik125_panel.is_some_and(|p| (p.btns & (1 << 2)) != 0);
        let preset_sub = if tonex.bypass {
            "BYPASSED".to_string()
        } else {
            format!("SLOT {:02}", tonex.active_slot + 1)
        };
        let preset_act = encoder_widget(
            ui,
            "ik125_enc_preset",
            enc_w,
            "PRESET",
            &preset_sub,
            if tonex.bypass { theme::WARN } else { CYAN },
            preset_pressed,
            "PRESET push-encoder\n• ◀ / ▶ or Scroll: Previous / Next preset\n• Click knob: Toggle Bypass\n• Right-click: Toggle Chromatic Tuner",
        );
        match preset_act {
            EncoderAction::Step(delta) => {
                if let Some(next_slot) = step_valid_slot(tonex, delta > 0) {
                    tonex.pedal_bank_preview = None;
                    out.push(Intent::Tonex(TonexIntent::SelectSlot(next_slot)));
                }
            }
            EncoderAction::Push => {
                out.push(Intent::Tonex(TonexIntent::ToggleBypass));
            }
            EncoderAction::AltPush => {
                out.push(Intent::Tonex(TonexIntent::SetCc {
                    cc: CC_TUNER,
                    value: if tonex.tuner_active { 0 } else { 127 },
                }));
            }
            EncoderAction::None => {}
        }
    });
}

fn show_word_leds(
    ui: &mut egui::Ui,
    tonex: &mut TonexManager,
    width: f32,
    looper_mode: bool,
    out: &mut Vec<Intent>,
) {
    // Matches `ik125_panel_ik129.c:661-712` word LED RGB mapping!
    let dark = Color32::from_rgb(56, 60, 72);
    let dim_off = tonex.tuner_active || tonex.bypass;

    let (amp_l, amp_r) = if dim_off {
        (dark, dark)
    } else {
        let a1 = tonex.fx[FX_NAM1].enabled;
        let a2 = tonex.fx[FX_NAM2].enabled && tonex.nam2_ready;
        match (a1, a2) {
            (true, true) => (Color32::from_rgb(30, 145, 255), Color32::from_rgb(255, 130, 25)),
            (true, false) => (Color32::from_rgb(30, 145, 255), Color32::from_rgb(30, 145, 255)),
            (false, true) => (Color32::from_rgb(255, 130, 25), Color32::from_rgb(255, 130, 25)),
            (false, false) => (dark, dark),
        }
    };

    let alt_col = if tonex.tuner_active {
        if tonex.tuner_locked && tonex.tuner_cents.abs() <= 4 {
            Color32::from_rgb(45, 235, 95)
        } else {
            dark
        }
    } else if looper_mode {
        Color32::from_rgb(40, 205, 255)
    } else if tonex.pedal_alt_preview {
        MAGENTA
    } else {
        dark
    };

    let (cab_l, cab_r) = if dim_off {
        (dark, dark)
    } else {
        let c1 = tonex.fx[FX_CAB1].enabled;
        let c2 = tonex.fx[FX_CAB2].enabled && !tonex.live_cab1_ir_long;
        match (c1, c2) {
            (true, true) => (Color32::from_rgb(35, 195, 255), Color32::from_rgb(185, 75, 255)),
            (true, false) => (Color32::from_rgb(35, 195, 255), Color32::from_rgb(35, 195, 255)),
            (false, true) => (Color32::from_rgb(185, 75, 255), Color32::from_rgb(185, 75, 255)),
            (false, false) => (dark, dark),
        }
    };

    let lens_w = ((width - 16.0) / 3.0).clamp(58.0, 120.0);
    let total_w = lens_w * 3.0 + 16.0;
    let pad = ((width - total_w) * 0.5).max(0.0);

    ui.horizontal(|ui| {
        if pad > 0.5 {
            ui.add_space(pad);
        }
        ui.spacing_mut().item_spacing.x = 8.0;

        if word_led_lens(ui, lens_w, "AMP", amp_l, amp_r, amp_l != dark || amp_r != dark)
            .on_hover_text("AMP backlit lens (LEDs 5 & 6): Blue = NAM 1, Orange = NAM 2 · Click to focus Amp")
            .clicked()
        {
            out.push(Intent::Tonex(TonexIntent::SelectNode(TonexSelection::Block(FX_NAM1))));
        }

        if word_led_lens(ui, lens_w, "ALT", alt_col, alt_col, alt_col != dark)
            .on_hover_text("ALT backlit lens (LEDs 10 & 11): Magenta = ALT knobs, Cyan = Looper, Green = In-Tune · Click to toggle ALT knob layer")
            .clicked()
        {
            tonex.pedal_alt_preview = !tonex.pedal_alt_preview;
        }

        if word_led_lens(ui, lens_w, "CAB", cab_l, cab_r, cab_l != dark || cab_r != dark)
            .on_hover_text("CAB backlit lens (LEDs 15 & 16): Cyan = Cab 1, Purple = Cab 2 · Click to focus Cab")
            .clicked()
        {
            out.push(Intent::Tonex(TonexIntent::SelectNode(TonexSelection::Block(FX_CAB1))));
        }
    });
}

fn show_knobs_row(ui: &mut egui::Ui, tonex: &mut TonexManager, looper_mode: bool, out: &mut Vec<Intent>) {
    let alt = tonex.pedal_alt_preview && !looper_mode;
    let param_pressed = tonex.ik125_panel.is_some_and(|p| (p.btns & (1 << 1)) != 0);

    egui::Frame::NONE
        .fill(CHASSIS_INNER)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(36, 40, 52)))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            let full_w = ui.available_width();
            let param_w = if full_w < 540.0 { 76.0 } else { 96.0 };
            let knob_slot_w = ((full_w - param_w - 24.0) / 5.0).clamp(62.0, 128.0);
            let total_w = param_w + 12.0 + knob_slot_w * 5.0 + 4.0 * 4.0;
            let pad = ((full_w - total_w) * 0.5).max(0.0);

            ui.horizontal(|ui| {
                if pad > 0.5 {
                    ui.add_space(pad);
                }
                ui.spacing_mut().item_spacing.x = 4.0;

                // Left: PARAMETER push-encoder (toggles ALT layer in virtual faceplate)
                ui.allocate_ui_with_layout(
                    vec2(param_w, 92.0),
                    egui::Layout::top_down(egui::Align::Center),
                    |ui| {
                        ui.add_space(4.0);
                        ui.label(RichText::new("PARAMETER").size(9.5).strong().color(theme::MUTED));
                        ui.add_space(3.0);
                        let (r, resp) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::click());
                        paint_encoder_cap(
                            ui.painter(),
                            r.center(),
                            17.0,
                            if alt { MAGENTA } else if looper_mode { CYAN } else { Color32::from_rgb(130, 140, 160) },
                            param_pressed || resp.is_pointer_button_down_on(),
                            resp.hovered(),
                        );
                        if resp
                            .on_hover_text("PARAMETER push-encoder · Click to switch Main ↔ ALT knob layer")
                            .clicked()
                        {
                            tonex.pedal_alt_preview = !tonex.pedal_alt_preview;
                        }
                        ui.add_space(3.0);
                        let badge = if looper_mode {
                            ("LOOPER", CYAN)
                        } else if alt {
                            ("ALT ON", MAGENTA)
                        } else {
                            ("MAIN", theme::MUTED)
                        };
                        ui.label(RichText::new(badge.0).size(9.5).monospace().strong().color(badge.1));
                    },
                );

                ui.add_space(8.0);

                // 5 Physical Knobs: GAIN, BASS, MID, TREBLE, VOLUME
                let accent = if looper_mode {
                    CYAN
                } else if alt {
                    MAGENTA
                } else {
                    Color32::from_rgb(245, 165, 65)
                };

                let sel_loop = (tonex.looper_sel as usize).min(2);
                let loop_tone = tonex.looper_tone[sel_loop];
                let loop_lvl = tonex.looper_loops[sel_loop].1;

                // Knob 0: GAIN / ALT INPUT TRIM
                let (k0_val, k0_fmt) = if alt {
                    (tonex.input_trim_cc, format_trim_db(tonex.input_trim_cc))
                } else {
                    (tonex.gain, format_0_10(tonex.gain))
                };
                if let Some(nv) = rotary_knob(
                    ui,
                    "ik125_k_gain",
                    knob_slot_w,
                    "GAIN",
                    "INPUT TRIM",
                    alt,
                    k0_val,
                    &k0_fmt,
                    accent,
                ) {
                    let cc = if alt { CC_INPUT_TRIM } else { CC_GAIN };
                    out.push(Intent::Tonex(TonexIntent::SetCc { cc, value: nv }));
                }

                // Knob 1: BASS / ALT GATE / LOOPER BASS
                let (k1_sub, k1_val, k1_fmt) = if looper_mode {
                    ("LOOP BASS", loop_tone[0], format_0_10(loop_tone[0]))
                } else if alt {
                    let v = tonex.fx[FX_GATE].p[0];
                    ("GATE", v, format_0_10(v))
                } else {
                    ("GATE", tonex.bass, format_0_10(tonex.bass))
                };
                if let Some(nv) = rotary_knob(
                    ui,
                    "ik125_k_bass",
                    knob_slot_w,
                    "BASS",
                    k1_sub,
                    alt || looper_mode,
                    k1_val,
                    &k1_fmt,
                    accent,
                ) {
                    if looper_mode {
                        out.push(Intent::ControlAction(TonexAction::SetLooperTone {
                            index: sel_loop as u8,
                            band: 0,
                            value: nv,
                        }));
                    } else if alt {
                        out.push(Intent::Tonex(TonexIntent::SetFxParam {
                            block: FX_GATE,
                            pidx: 0,
                            value: nv,
                        }));
                    } else {
                        out.push(Intent::Tonex(TonexIntent::SetCc { cc: CC_BASS, value: nv }));
                    }
                }

                // Knob 2: MID / ALT COMP / LOOPER MID
                let (k2_sub, k2_val, k2_fmt) = if looper_mode {
                    ("LOOP MID", loop_tone[1], format_0_10(loop_tone[1]))
                } else if alt {
                    let v = tonex.fx[FX_COMP].p[0];
                    ("COMP", v, format_0_10(v))
                } else {
                    ("COMP", tonex.mid, format_0_10(tonex.mid))
                };
                if let Some(nv) = rotary_knob(
                    ui,
                    "ik125_k_mid",
                    knob_slot_w,
                    "MID",
                    k2_sub,
                    alt || looper_mode,
                    k2_val,
                    &k2_fmt,
                    accent,
                ) {
                    if looper_mode {
                        out.push(Intent::ControlAction(TonexAction::SetLooperTone {
                            index: sel_loop as u8,
                            band: 1,
                            value: nv,
                        }));
                    } else if alt {
                        out.push(Intent::Tonex(TonexIntent::SetFxParam {
                            block: FX_COMP,
                            pidx: 0,
                            value: nv,
                        }));
                    } else {
                        out.push(Intent::Tonex(TonexIntent::SetCc { cc: CC_MID, value: nv }));
                    }
                }

                // Knob 3: TREBLE / ALT REVERB / LOOPER TREBLE
                let (k3_sub, k3_val, k3_fmt) = if looper_mode {
                    ("LOOP TREB", loop_tone[2], format_0_10(loop_tone[2]))
                } else if alt {
                    let v = tonex.fx[FX_REVERB].p[2];
                    ("REVERB", v, format_0_10(v))
                } else {
                    ("REVERB", tonex.treble, format_0_10(tonex.treble))
                };
                if let Some(nv) = rotary_knob(
                    ui,
                    "ik125_k_treble",
                    knob_slot_w,
                    "TREBLE",
                    k3_sub,
                    alt || looper_mode,
                    k3_val,
                    &k3_fmt,
                    accent,
                ) {
                    if looper_mode {
                        out.push(Intent::ControlAction(TonexAction::SetLooperTone {
                            index: sel_loop as u8,
                            band: 2,
                            value: nv,
                        }));
                    } else if alt {
                        out.push(Intent::Tonex(TonexIntent::SetFxParam {
                            block: FX_REVERB,
                            pidx: 2,
                            value: nv,
                        }));
                    } else {
                        out.push(Intent::Tonex(TonexIntent::SetCc { cc: CC_TREBLE, value: nv }));
                    }
                }

                // Knob 4: VOLUME / ALT DELAY / LOOPER LEVEL
                let (k4_sub, k4_val, k4_fmt) = if looper_mode {
                    ("LOOP LVL", loop_lvl, format_0_10(loop_lvl))
                } else if alt {
                    let v = tonex.fx[FX_DELAY].p[2];
                    ("DELAY", v, format_0_10(v))
                } else {
                    ("DELAY", tonex.volume, format_0_10(tonex.volume))
                };
                if let Some(nv) = rotary_knob(
                    ui,
                    "ik125_k_volume",
                    knob_slot_w,
                    "VOLUME",
                    k4_sub,
                    alt || looper_mode,
                    k4_val,
                    &k4_fmt,
                    accent,
                ) {
                    if looper_mode {
                        out.push(Intent::ControlAction(TonexAction::SetLooperLevel {
                            index: sel_loop as u8,
                            value: nv,
                        }));
                    } else if alt {
                        out.push(Intent::Tonex(TonexIntent::SetFxEnable {
                            block: FX_DELAY,
                            enabled: nv > 2,
                        }));
                        out.push(Intent::Tonex(TonexIntent::SetFxParam {
                            block: FX_DELAY,
                            pidx: 2,
                            value: nv,
                        }));
                    } else {
                        out.push(Intent::Tonex(TonexIntent::SetCc { cc: CC_VOLUME, value: nv }));
                    }
                }
            });
        });
}

fn show_footswitches_row(
    ui: &mut egui::Ui,
    tonex: &mut TonexManager,
    active_bank: u8,
    bank_previewing: bool,
    looper_mode: bool,
    blink_on: bool,
    out: &mut Vec<Intent>,
) {
    // Bank bar (Preset mode) or Looper control strip (Looper mode)
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if looper_mode {
            ui.label(
                RichText::new(format!("3-TRACK LOOPER · {}% SDRAM", tonex.looper_mem))
                    .size(11.0)
                    .strong()
                    .color(CYAN),
            );
            if ui
                .small_button("Stop All (B+C)")
                .on_hover_text("Stop all 3 loops (physical: press Footswitches B + C together)")
                .clicked()
            {
                out.push(Intent::ControlAction(TonexAction::LooperStop(3)));
            }
            ui.label(
                RichText::new("Click A/B/C: Rec / Play / Mute · Right-click: Clear loop")
                    .size(10.5)
                    .color(theme::MUTED),
            );
        } else {
            if ui
                .small_button("◀ A+B  Bank −")
                .on_hover_text("Previous bank of 3 slots (physical: press Footswitches A + B together)")
                .clicked()
            {
                let prev = if active_bank == 0 { NUM_BANKS - 1 } else { active_bank - 1 };
                tonex.pedal_bank_preview = (prev != tonex.active_slot / 3).then_some(prev);
            }
            let first_slot = active_bank * 3 + 1;
            let last_slot = ((active_bank * 3 + 3) as usize).min(NUM_SLOTS);
            let bank_txt = if bank_previewing {
                format!("BANK {:02} / {:02}  (Slots {:02}–{:02} · pick A/B/C)", active_bank + 1, NUM_BANKS, first_slot, last_slot)
            } else {
                format!("BANK {:02} / {:02}  (Slots {:02}–{:02})", active_bank + 1, NUM_BANKS, first_slot, last_slot)
            };
            ui.label(
                RichText::new(bank_txt)
                    .size(11.0)
                    .monospace()
                    .strong()
                    .color(if bank_previewing { theme::WARN } else { theme::TEXT }),
            );
            if ui
                .small_button("Bank +  B+C ▶")
                .on_hover_text("Next bank of 3 slots (physical: press Footswitches B + C together)")
                .clicked()
            {
                let next = (active_bank + 1) % NUM_BANKS;
                tonex.pedal_bank_preview = (next != tonex.active_slot / 3).then_some(next);
            }

            // Quick clickable bank dots (1..6)
            ui.add_space(4.0);
            for b in 0..NUM_BANKS {
                let is_cur = b == active_bank;
                let has_active = b == tonex.active_slot / 3;
                let lbl = format!("{}", b + 1);
                let col = if is_cur {
                    if bank_previewing { theme::WARN } else { CYAN }
                } else if has_active {
                    theme::TEXT
                } else {
                    theme::MUTED
                };
                if ui
                    .selectable_label(is_cur, RichText::new(lbl).size(10.5).monospace().color(col))
                    .on_hover_text(format!("Preview Bank {:02}", b + 1))
                    .clicked()
                {
                    tonex.pedal_bank_preview = (b != tonex.active_slot / 3).then_some(b);
                }
            }
        }
    });

    ui.add_space(6.0);

    // 3 Chrome Stomp Footswitches (A, B, C)
    let gap = 10.0;
    let sw_w = ((ui.available_width() - gap * 2.0) / 3.0).max(100.0);
    let letters = ['A', 'B', 'C'];

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for i in 0..3u8 {
            let phys_pressed = tonex.ik125_panel.is_some_and(|p| (p.btns & (1 << (3 + i))) != 0);
            if looper_mode {
                let (state, _out_lvl, _in_lvl, tenths) = tonex.looper_loops[i as usize];
                let (ring_col, lit, sub_title) = match state {
                    1 => (Color32::from_rgb(245, 55, 55), true, format!("REC · {:.1}s", tenths as f32 * 0.1)),
                    2 => (Color32::from_rgb(35, 235, 95), true, format!("PLAY · {:.1}s", tenths as f32 * 0.1)),
                    3 => (Color32::from_rgb(245, 180, 45), blink_on, format!("MUTE · {:.1}s", tenths as f32 * 0.1)),
                    _ => (Color32::from_rgb(55, 62, 78), false, "EMPTY".to_string()),
                };
                let resp = footswitch_card(
                    ui,
                    ("ik125_fs", i),
                    sw_w,
                    letters[i as usize],
                    &format!("LOOP {}", i + 1),
                    &sub_title,
                    ring_col,
                    lit,
                    tonex.looper_sel == i,
                    phys_pressed,
                    true,
                )
                .on_hover_text(format!("Footswitch {} · Click: Rec / Play / Mute Loop {} · Right-click: Clear Loop {}", letters[i as usize], i + 1, i + 1));
                if resp.clicked() {
                    out.push(Intent::ControlAction(TonexAction::LooperTap(i)));
                } else if resp.secondary_clicked() {
                    out.push(Intent::ControlAction(TonexAction::LooperClear(i)));
                }
            } else {
                let slot = active_bank * 3 + i;
                let in_range = (slot as usize) < NUM_SLOTS;
                let connected = tonex.is_connected();
                let usable = in_range && (!connected || ((tonex.valid_mask >> slot) & 1) != 0);
                let is_active = in_range && slot == tonex.active_slot;
                let slot_col = if in_range {
                    slot_ring_color(tonex, slot)
                } else {
                    Color32::from_rgb(30, 33, 40)
                };

                // Exact LED ring logic from `ik125_panel_ik129.c:593-659`
                let (ring_col, lit) = if tonex.tuner_active {
                    tuner_footswitch_led(tonex, i, blink_on)
                } else if !usable {
                    (Color32::from_rgb(34, 38, 46), false)
                } else if bank_previewing {
                    (if blink_on { slot_col } else { slot_col.gamma_multiply(0.28) }, blink_on)
                } else if is_active {
                    if tonex.bypass {
                        (if blink_on { slot_col.gamma_multiply(0.45) } else { Color32::from_rgb(32, 35, 42) }, blink_on)
                    } else {
                        (slot_col, true)
                    }
                } else {
                    (Color32::from_rgb(76, 82, 96), false)
                };

                let top_badge = if in_range {
                    format!("SLOT {:02}", slot + 1)
                } else {
                    "—".to_string()
                };
                let name = if !in_range {
                    "UNUSED".to_string()
                } else if !usable {
                    "EMPTY".to_string()
                } else {
                    let n = tonex.presets().get(slot as usize).map(|p| p.name.trim()).unwrap_or("");
                    if n.is_empty() {
                        format!("Preset {:02}", slot + 1)
                    } else {
                        n.to_string()
                    }
                };

                let resp = footswitch_card(
                    ui,
                    ("ik125_fs", i),
                    sw_w,
                    letters[i as usize],
                    &top_badge,
                    &name,
                    ring_col,
                    lit,
                    is_active && !bank_previewing,
                    phys_pressed,
                    usable,
                )
                .on_hover_text(if !in_range {
                    "Bank 6 only uses Footswitch A (Slot 16)".to_string()
                } else if !usable {
                    format!("Slot {:02} is empty on the pedal", slot + 1)
                } else if is_active && !bank_previewing {
                    format!("Footswitch {} (Active: Slot {:02}) · Click to toggle Bypass", letters[i as usize], slot + 1)
                } else {
                    format!("Footswitch {} · Click to select Slot {:02} ({name})", letters[i as usize], slot + 1)
                });

                if usable && resp.clicked() {
                    if tonex.tuner_active {
                        out.push(Intent::Tonex(TonexIntent::SetCc { cc: CC_TUNER, value: 0 }));
                    } else if is_active && !bank_previewing {
                        out.push(Intent::Tonex(TonexIntent::ToggleBypass));
                    } else {
                        tonex.pedal_bank_preview = None;
                        out.push(Intent::Tonex(TonexIntent::SelectSlot(slot)));
                    }
                }
            }
        }
    });
}

// ── Custom Painted Hardware Primitives ──────────────────────────────────────────────────────────

fn status_pill(ui: &mut egui::Ui, text: &str, col: Color32) -> egui::Response {
    egui::Frame::NONE
        .fill(col.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0_f32, col.gamma_multiply(0.65)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| ui.label(RichText::new(text).size(10.0).monospace().strong().color(col)))
        .response
}

fn paint_14seg_display(ui: &mut egui::Ui, width: f32, height: f32, text: &str, glow_col: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter();

    // Recessed glossy black bezel
    p.rect_filled(rect, CornerRadius::same(7), DISPLAY_BG);
    p.rect_stroke(rect, CornerRadius::same(7), Stroke::new(1.5_f32, DISPLAY_EDGE), StrokeKind::Inside);

    // 8 discrete alphanumeric character cells (like the dual 4-digit DIS1/DIS2 modules)
    let pad_x = 10.0;
    let inner = Rect::from_min_max(
        pos2(rect.left() + pad_x, rect.top() + 5.0),
        pos2(rect.right() - pad_x, rect.bottom() - 5.0),
    );
    let cell_gap = 3.0;
    let cell_w = ((inner.width() - cell_gap * 7.0) / 8.0).max(12.0);
    let chars: Vec<char> = text.chars().take(8).collect();
    let font_sz = (cell_w * 0.78).clamp(13.0, 24.0);

    for i in 0..8 {
        let x0 = inner.left() + i as f32 * (cell_w + cell_gap);
        let cell = Rect::from_min_size(pos2(x0, inner.top()), vec2(cell_w, inner.height()));

        // Subtle unlit ghost matrix cell background
        p.rect_filled(cell, CornerRadius::same(3), Color32::from_rgb(12, 14, 18));
        p.text(
            cell.center(),
            Align2::CENTER_CENTER,
            "8",
            FontId::monospace(font_sz),
            Color32::from_rgb(22, 25, 32),
        );

        let ch = chars.get(i).copied().unwrap_or(' ');
        if ch != ' ' {
            // Soft phosphor glow halo behind active glyph
            p.text(
                cell.center(),
                Align2::CENTER_CENTER,
                ch.to_string(),
                FontId::monospace(font_sz + 1.5),
                glow_col.gamma_multiply(0.28),
            );
            p.text(
                cell.center(),
                Align2::CENTER_CENTER,
                ch.to_string(),
                FontId::monospace(font_sz),
                glow_col,
            );
        }
    }

    resp
}

fn word_led_lens(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    col_l: Color32,
    col_r: Color32,
    lit: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 22.0), Sense::click());
    let p = ui.painter();
    let bg = if lit {
        col_l.gamma_multiply(0.20)
    } else if resp.hovered() {
        Color32::from_rgb(28, 31, 40)
    } else {
        Color32::from_rgb(13, 15, 20)
    };
    p.rect_filled(rect, CornerRadius::same(5), bg);
    if lit && col_l != col_r {
        // Dual AMP/CAB split glow: right half tinted with col_r!
        let right = Rect::from_min_max(pos2(rect.center().x, rect.top()), rect.max);
        p.rect_filled(right, CornerRadius::same(5), col_r.gamma_multiply(0.22));
    }
    let edge = if lit {
        Stroke::new(1.2_f32, col_l.gamma_multiply(0.85))
    } else {
        Stroke::new(1.0_f32, Color32::from_rgb(38, 42, 54))
    };
    p.rect_stroke(rect, CornerRadius::same(5), edge, StrokeKind::Inside);

    // Tiny L / R LED emitter dots matching the dual LED pairs under the white diffuser bar
    let dot_y = rect.center().y;
    p.circle_filled(pos2(rect.left() + 8.0, dot_y), 2.5, col_l);
    p.circle_filled(pos2(rect.right() - 8.0, dot_y), 2.5, col_r);

    let txt_col = if lit { Color32::from_rgb(245, 248, 255) } else { Color32::from_rgb(86, 92, 108) };
    p.text(rect.center(), Align2::CENTER_CENTER, label, FontId::monospace(11.0), txt_col);

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

enum EncoderAction {
    None,
    Step(i8),
    Push,
    AltPush,
}

#[allow(clippy::too_many_arguments)]
fn encoder_widget(
    ui: &mut egui::Ui,
    id: &str,
    width: f32,
    title: &str,
    subtitle: &str,
    accent: Color32,
    phys_pressed: bool,
    tooltip: &str,
) -> EncoderAction {
    let mut act = EncoderAction::None;
    ui.allocate_ui_with_layout(
        vec2(width, 86.0),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            ui.label(RichText::new(title).size(10.0).strong().color(theme::MUTED));
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                let row_w = 22.0 + 40.0 + 22.0 + 8.0;
                let pad = ((width - row_w) * 0.5).max(0.0);
                if pad > 0.5 {
                    ui.add_space(pad);
                }
                ui.spacing_mut().item_spacing.x = 4.0;
                if ui.add_sized(vec2(22.0, 24.0), egui::Button::new("◀").small()).clicked() {
                    act = EncoderAction::Step(-1);
                }
                let (rect, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
                paint_encoder_cap(
                    ui.painter(),
                    rect.center(),
                    18.0,
                    accent,
                    phys_pressed || resp.is_pointer_button_down_on(),
                    resp.hovered(),
                );
                let resp = resp.on_hover_text(tooltip);
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    let scroll = ui.ctx().input(|i| i.smooth_scroll_delta.y);
                    if scroll > 4.0 {
                        act = EncoderAction::Step(1);
                    } else if scroll < -4.0 {
                        act = EncoderAction::Step(-1);
                    }
                }
                if resp.clicked() {
                    act = EncoderAction::Push;
                } else if resp.secondary_clicked() {
                    act = EncoderAction::AltPush;
                }
                if ui.add_sized(vec2(22.0, 24.0), egui::Button::new("▶").small()).clicked() {
                    act = EncoderAction::Step(1);
                }
            });
            ui.add_space(2.0);
            ui.label(RichText::new(subtitle).size(10.0).monospace().strong().color(accent));
        },
    );
    let _ = id;
    act
}

fn paint_encoder_cap(
    p: &egui::Painter,
    center: Pos2,
    r: f32,
    accent: Color32,
    pressed: bool,
    hovered: bool,
) {
    let r_cap = if pressed { r - 1.2 } else { r };
    p.circle_filled(center, r + 2.0, Color32::from_rgb(10, 12, 16));
    p.circle_stroke(
        center,
        r + 1.5,
        Stroke::new(if hovered { 1.8_f32 } else { 1.2_f32 }, accent.gamma_multiply(if hovered { 0.95 } else { 0.55 })),
    );
    p.circle_filled(center, r_cap, Color32::from_rgb(44, 49, 60));
    p.circle_filled(center, r_cap * 0.76, Color32::from_rgb(30, 34, 43));
    // Knurled rim notches around encoder
    for k in 0..12 {
        let a = (k as f32) * std::f32::consts::TAU / 12.0;
        let p0 = pos2(center.x + a.cos() * (r_cap * 0.80), center.y + a.sin() * (r_cap * 0.80));
        let p1 = pos2(center.x + a.cos() * (r_cap * 0.96), center.y + a.sin() * (r_cap * 0.96));
        p.line_segment([p0, p1], Stroke::new(1.0_f32, Color32::from_rgb(76, 84, 100)));
    }
    p.circle_filled(center, 2.5, accent);
}

#[allow(clippy::too_many_arguments)]
fn rotary_knob(
    ui: &mut egui::Ui,
    id: &str,
    slot_w: f32,
    main_label: &str,
    alt_label: &str,
    alt_active: bool,
    value: u8,
    formatted: &str,
    accent: Color32,
) -> Option<u8> {
    let mut changed: Option<u8> = None;

    ui.allocate_ui_with_layout(
        vec2(slot_w, 92.0),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            let top_col = if alt_active { theme::MUTED } else { Color32::from_rgb(225, 230, 240) };
            ui.label(RichText::new(main_label).size(10.0).strong().color(top_col));

            let dial_sz = 46.0;
            let (rect, resp) = ui.allocate_exact_size(vec2(dial_sz, dial_sz), Sense::click_and_drag());
            let _ = id;
            let center = rect.center();
            let radius = 18.0;

            let frac = (value as f32 / 127.0).clamp(0.0, 1.0);
            let start_ang = std::f32::consts::FRAC_PI_4 * 3.0; // 135° (bottom-left, 7:30)
            let sweep = std::f32::consts::FRAC_PI_2 * 3.0; // 270° clockwise to 4:30
            let val_ang = start_ang + frac * sweep;

            let p = ui.painter();
            // Background track arc
            paint_arc(p, center, radius + 3.5, start_ang, start_ang + sweep, 20, Stroke::new(2.5_f32, Color32::from_rgb(38, 43, 54)));
            // Active value arc
            if frac > 0.005 {
                let steps = ((frac * 20.0).ceil() as usize).max(2);
                paint_arc(p, center, radius + 3.5, start_ang, val_ang, steps, Stroke::new(2.8_f32, accent));
            }
            // Aluminum knob body
            p.circle_filled(center, radius, Color32::from_rgb(38, 42, 52));
            p.circle_stroke(
                center,
                radius,
                Stroke::new(1.2_f32, if resp.hovered() || resp.dragged() { accent } else { Color32::from_rgb(76, 84, 100) }),
            );
            p.circle_filled(center, radius * 0.72, Color32::from_rgb(24, 27, 34));
            // Pointer line
            let tip = pos2(center.x + val_ang.cos() * (radius * 0.85), center.y + val_ang.sin() * (radius * 0.85));
            let base = pos2(center.x + val_ang.cos() * (radius * 0.25), center.y + val_ang.sin() * (radius * 0.25));
            p.line_segment([base, tip], Stroke::new(2.4_f32, Color32::WHITE));

            // Drag vertically (or horizontally) + scroll wheel + double-click reset to 64
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            }
            if resp.dragged() {
                let delta = ui.ctx().input(|i| i.pointer.delta());
                let step = (-delta.y + delta.x * 0.5) * 0.65;
                if step.abs() >= 0.4 {
                    let nv = (value as f32 + step).round().clamp(0.0, 127.0) as u8;
                    if nv != value {
                        changed = Some(nv);
                    }
                }
            } else if resp.hovered() {
                let scroll = ui.ctx().input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 2.0 {
                    let step = if scroll > 0.0 { 2i16 } else { -2i16 };
                    let nv = (value as i16 + step).clamp(0, 127) as u8;
                    if nv != value {
                        changed = Some(nv);
                    }
                }
            }
            if resp.double_clicked() && value != 64 {
                changed = Some(64);
            }
            resp.on_hover_text(format!(
                "{} ({})\nDrag up/down or scroll to adjust · Double-click to center (5.0)",
                if alt_active { alt_label } else { main_label },
                formatted
            ));

            ui.label(RichText::new(formatted).size(10.0).monospace().color(Color32::from_rgb(220, 225, 235)));
            let sub_col = if alt_active { accent } else { Color32::from_rgb(94, 102, 120) };
            ui.label(RichText::new(alt_label).size(9.0).strong().color(sub_col));
        },
    );

    changed
}

fn paint_arc(p: &egui::Painter, center: Pos2, radius: f32, a0: f32, a1: f32, steps: usize, stroke: Stroke) {
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let a = a0 + (a1 - a0) * t;
        pts.push(pos2(center.x + a.cos() * radius, center.y + a.sin() * radius));
    }
    p.add(egui::Shape::line(pts, stroke));
}

#[allow(clippy::too_many_arguments)]
fn footswitch_card(
    ui: &mut egui::Ui,
    id: (&str, u8),
    width: f32,
    letter: char,
    top_badge: &str,
    name: &str,
    ring_col: Color32,
    lit: bool,
    selected: bool,
    phys_pressed: bool,
    enabled: bool,
) -> egui::Response {
    let height = 74.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let _ = id;
    let p = ui.painter();

    let hovered = resp.hovered() && enabled;
    let pressed = phys_pressed || (resp.is_pointer_button_down_on() && enabled);

    let bg = if selected {
        ring_col.gamma_multiply(0.11)
    } else if hovered {
        Color32::from_rgb(28, 32, 42)
    } else {
        CHASSIS_INNER
    };
    let border = if selected {
        Stroke::new(1.5_f32, ring_col.gamma_multiply(0.75))
    } else if hovered {
        Stroke::new(1.2_f32, Color32::from_rgb(80, 90, 112))
    } else {
        Stroke::new(1.0_f32, Color32::from_rgb(38, 42, 54))
    };

    p.rect_filled(rect, CornerRadius::same(10), bg);
    p.rect_stroke(rect, CornerRadius::same(10), border, StrokeKind::Inside);

    // Left: Chrome stomp plunger surrounded by glowing RGB LED ring
    let sw_center = pos2(rect.left() + 34.0, rect.center().y);
    if lit {
        p.circle_filled(sw_center, 24.0, ring_col.gamma_multiply(0.16));
        p.circle_filled(sw_center, 20.5, ring_col.gamma_multiply(0.28));
    }
    p.circle_stroke(
        sw_center,
        18.0,
        Stroke::new(if lit { 3.5_f32 } else { 2.2_f32 }, ring_col),
    );
    // Chrome nut & plunger
    let plunger_r = if pressed { 11.2 } else { 12.6 };
    p.circle_filled(sw_center, 14.5, Color32::from_rgb(56, 62, 74));
    p.circle_filled(sw_center, plunger_r, Color32::from_rgb(175, 184, 198));
    p.circle_filled(
        pos2(sw_center.x - 2.5, sw_center.y - 2.5),
        plunger_r * 0.55,
        Color32::from_rgb(224, 230, 240),
    );
    p.text(
        sw_center,
        Align2::CENTER_CENTER,
        letter.to_string(),
        FontId::monospace(12.5),
        Color32::from_rgb(22, 26, 34),
    );

    // Right: Slot badge + preset / loop name
    let text_x = rect.left() + 62.0;
    let max_text_w = (rect.right() - text_x - 8.0).max(24.0);
    let badge_col = if lit { ring_col } else { theme::MUTED };
    p.text(
        pos2(text_x, rect.top() + 18.0),
        Align2::LEFT_CENTER,
        top_badge,
        FontId::monospace(10.5),
        badge_col,
    );

    let mut job = egui::text::LayoutJob::simple_singleline(
        name.to_string(),
        FontId::proportional(13.0),
        if enabled { Color32::from_rgb(236, 240, 248) } else { theme::MUTED },
    );
    job.wrap.max_width = max_text_w;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = p.layout_job(job);
    p.galley(pos2(text_x, rect.top() + 34.0), galley, Color32::WHITE);

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

// ── Formatting & Firmware Parity Helpers ────────────────────────────────────────────────────────

fn format_display_text(
    tonex: &TonexManager,
    active_bank: u8,
    bank_previewing: bool,
    looper_mode: bool,
) -> (String, Color32, String) {
    if tonex.tuner_active {
        if !tonex.tuner_locked {
            return ("-- -- --".into(), CYAN, "Chromatic Tuner — pluck a string".into());
        }
        let note = NOTE_NAMES[(tonex.tuner_note as usize) % 12];
        let c = tonex.tuner_cents;
        let (txt, col) = if c.abs() <= 4 {
            (format!("== {note} =="), Color32::from_rgb(55, 240, 100))
        } else if c < -15 {
            (format!(">> {note}   "), Color32::from_rgb(250, 75, 75))
        } else if c < 0 {
            (format!(" > {note}   "), Color32::from_rgb(255, 190, 50))
        } else if c > 15 {
            (format!("   {note} <<"), Color32::from_rgb(250, 75, 75))
        } else {
            (format!("   {note} < "), Color32::from_rgb(255, 190, 50))
        };
        return (txt, col, format!("Tuner: {} ({:+} cents)", note.trim(), c));
    }
    if tonex.bypass {
        return (" BYPASS ".into(), Color32::from_rgb(255, 185, 55), "Pedal is Bypassed".into());
    }
    if looper_mode {
        return (" LOOPER ".into(), CYAN, "3-Track SDRAM Looper Mode".into());
    }
    if bank_previewing {
        let txt = format!("BANK {:02} ", active_bank + 1);
        return (
            txt,
            Color32::from_rgb(255, 195, 65),
            format!("Previewing Bank {:02} — click Footswitch A, B, or C to load slot", active_bank + 1),
        );
    }
    let slot = tonex.active_slot;
    let raw_name = tonex
        .presets()
        .get(slot as usize)
        .map(|p| p.name.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("PRESET");
    let upper = raw_name.to_ascii_uppercase();
    let full = format!("{:02} {upper}", slot + 1);
    let shown: String = full.chars().take(8).collect();
    (
        format!("{shown:<8}"),
        Color32::from_rgb(245, 248, 255),
        format!("8-char 14-segment display: \"{full}\""),
    )
}

fn slot_ring_color(tonex: &TonexManager, slot: u8) -> Color32 {
    let ci = if slot == tonex.active_slot {
        (tonex.color_idx as usize) & 7
    } else {
        tonex.presets().get(slot as usize).map(|p| (p.color_idx as usize) & 7).unwrap_or(0)
    };
    IK125_PALETTE[ci]
}

fn tuner_footswitch_led(tonex: &TonexManager, fs_idx: u8, blink_on: bool) -> (Color32, bool) {
    let off = Color32::from_rgb(35, 38, 46);
    if !tonex.tuner_locked {
        if fs_idx == 1 {
            return (if blink_on { CYAN } else { CYAN.gamma_multiply(0.35) }, blink_on);
        }
        return (off, false);
    }
    let c = tonex.tuner_cents;
    match fs_idx {
        0 if c < -15 => (Color32::from_rgb(250, 55, 55), true),
        0 if c < -4 => (Color32::from_rgb(255, 170, 30), true),
        1 if c.abs() <= 4 => (Color32::from_rgb(40, 240, 85), true),
        1 if c.abs() <= 15 => (Color32::from_rgb(40, 195, 70), true),
        2 if c > 15 => (Color32::from_rgb(250, 55, 55), true),
        2 if c > 4 => (Color32::from_rgb(255, 170, 30), true),
        _ => (off, false),
    }
}

fn short_block_name(tonex: &TonexManager, blk: usize) -> &'static str {
    if blk == FX_NAM1 {
        return "AMP1";
    }
    if blk == FX_NAM2 {
        return "AMP2";
    }
    if blk == FX_CAB1 {
        return "CAB1";
    }
    if blk == FX_CAB2 {
        return "CAB2";
    }
    let eff = fx_effective_block(blk, tonex.fx[blk].model);
    match eff {
        FX_GATE => "GATE",
        FX_COMP => "COMP",
        FX_DRIVE => "DRV ",
        FX_EQ => "EQ  ",
        FX_FILTER => "FILT",
        FX_MOD => "MOD1",
        FX_MOD2 => "MOD2",
        FX_PITCH => "PTCH",
        FX_DELAY => "DLY ",
        FX_REVERB => "REV ",
        FX_ACOUSTIC => "ACOU",
        FX_FREEZE => "FRZ ",
        FX_DRIVE2 => "BST ",
        FX_FEEDBACK => "FDBK",
        FX_DYNEQ => "DEQ ",
        _ => "FX  ",
    }
}

fn step_chain_block(tonex: &TonexManager, cur: usize, forward: bool) -> usize {
    let n = tonex.chain_order.len();
    let idx = tonex.chain_order.iter().position(|&b| b as usize == cur).unwrap_or(0);
    let next = if forward { (idx + 1) % n } else { (idx + n - 1) % n };
    tonex.chain_order[next] as usize
}

fn step_valid_slot(tonex: &TonexManager, forward: bool) -> Option<u8> {
    let connected = tonex.is_connected();
    for step in 1..=NUM_SLOTS {
        let cand = if forward {
            (tonex.active_slot as usize + step) % NUM_SLOTS
        } else {
            (tonex.active_slot as usize + NUM_SLOTS - step) % NUM_SLOTS
        };
        if !connected || ((tonex.valid_mask >> cand) & 1) != 0 {
            return Some(cand as u8);
        }
    }
    None
}

fn format_0_10(cc: u8) -> String {
    format!("{:.1}", (cc as f32 / 127.0) * 10.0)
}

fn format_trim_db(cc: u8) -> String {
    let db = ((cc as f32 - 64.0) / 63.0 * 15.0).clamp(-15.0, 15.0);
    format!("{db:+.1} dB")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_text_matches_ik125_firmware_modes() {
        let mut mgr = TonexManager::new(egui::Context::default());
        mgr.pedal_model = crate::sdp::PedalModel::TonexPedal;
        mgr.active_slot = 0;
        mgr.presets_mut()[0].name = "Twin Clean".into();

        let (txt, _, _) = format_display_text(&mgr, 0, false, false);
        assert_eq!(txt, "01 TWIN ");

        let (bank_txt, _, _) = format_display_text(&mgr, 2, true, false);
        assert_eq!(bank_txt, "BANK 03 ");

        mgr.bypass = true;
        let (byp_txt, _, _) = format_display_text(&mgr, 0, false, false);
        assert_eq!(byp_txt, " BYPASS ");

        mgr.bypass = false;
        let (lp_txt, _, _) = format_display_text(&mgr, 0, false, true);
        assert_eq!(lp_txt, " LOOPER ");

        mgr.tuner_active = true;
        mgr.tuner_locked = true;
        mgr.tuner_note = 9; // A
        mgr.tuner_cents = 0;
        let (tun_txt, _, _) = format_display_text(&mgr, 0, false, false);
        assert_eq!(tun_txt, "== A  ==");
    }

    #[test]
    fn faceplate_renders_cleanly_across_modes_and_widths() {
        let ctx = egui::Context::default();
        let mut mgr = TonexManager::new(ctx.clone());
        mgr.pedal_model = crate::sdp::PedalModel::TonexPedal;
        mgr.ik125_panel = Some(pod_midi::tonex::Ik125PanelStatus {
            uart_idx: 1,
            ready: true,
            knobs_valid: 0x1F,
            btns: 0,
            rx_ok: 42,
            rx_crc_err: 0,
            rx_overruns: 0,
            knobs: [64, 64, 64, 64, 100],
            diag_override: false,
        });

        for &(width, alt, looper, tuner) in &[
            (960.0_f32, false, false, false),
            (520.0_f32, true, false, false),
            (840.0_f32, false, true, false),
            (840.0_f32, false, false, true),
        ] {
            mgr.pedal_alt_preview = alt;
            mgr.stomp_mode = if looper { 3 } else { 0 };
            mgr.tuner_active = tuner;
            let mut out = Vec::new();
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 600.0))),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    show(ui, &mut mgr, &mut out);
                });
            });
        }
    }
}
