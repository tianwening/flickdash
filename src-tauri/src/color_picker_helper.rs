//! The isolated process that owns the global color picker.
//!
//! The helper consumes the reusable capture and overlay layers, applies the
//! pure picker state machine and emits only versioned protocol messages. It
//! never writes the clipboard; the launcher validates the request and sends
//! an acknowledgement after the real write succeeds.

use std::io::{BufRead, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use flickdash_core::color_picker::{
    ColorFormat, ColorGrid, CopyState, PickerDirection, PickerGesture, PickerOutcome,
    PickerReading, PickerState, PixelPoint, Rgb8,
};
use flickdash_platform::screen_capture::{ScreenError, ScreenPoint, Session};
use flickdash_platform::screen_overlay::{Overlay, OverlayEvent, PhysicalKey, PointerButton};

use crate::color_picker::HELPER_ARG;
use crate::color_picker_protocol::{HelperEvent, HostMessage, StartConfig, HELPER_FAILED_CODE};

const SESSION_LIMIT: Duration = Duration::from_secs(300);
const CONFIRM_SHOW: Duration = Duration::from_millis(900);
const POLL_INTERVAL: Duration = Duration::from_millis(16);
const SAMPLE_MAX_AGE: Duration = Duration::from_millis(500);
const SAMPLE_RADIUS: u32 = 7;

/// Runs the helper entry point when this process was started for it.
pub fn run_if_requested() -> Option<i32> {
    if !std::env::args().skip(1).any(|arg| arg == HELPER_ARG) {
        return None;
    }
    Some(helper_main())
}

fn helper_main() -> i32 {
    eprintln!("flickdash: color picker helper starting");
    if let Err(error) = flickdash_platform::screen_overlay::prepare_helper() {
        emit_event(&HelperEvent::Error {
            code: screen_error_code(error),
        });
        return 1;
    }
    let config = match read_config() {
        Some(config) => config,
        None => {
            emit_event(&HelperEvent::Error {
                code: HELPER_FAILED_CODE.to_string(),
            });
            flickdash_platform::screen_overlay::finish_helper();
            return 1;
        }
    };
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let outcome =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_helper(&config)));
        let code = match outcome {
            Ok(true) => 0,
            Ok(false) => 1,
            Err(_) => {
                eprintln!("flickdash: color picker helper panicked");
                emit_event(&HelperEvent::Error {
                    code: HELPER_FAILED_CODE.to_string(),
                });
                1
            }
        };
        let _ = sender.send(code);
        flickdash_platform::screen_overlay::finish_helper();
    });
    flickdash_platform::screen_overlay::run_helper_loop();
    receiver.recv().unwrap_or(1)
}

fn read_config() -> Option<StartConfig> {
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).ok()?;
    match serde_json::from_str::<HostMessage>(line.trim()).ok()? {
        HostMessage::Start(config) if config.valid() => Some(*config),
        HostMessage::Start(_) | HostMessage::Ack { .. } => None,
    }
}

fn emit_event(event: &HelperEvent) {
    let line = serde_json::to_string(event).unwrap_or_else(|_| {
        r#"{"type":"error","code":"error.color_picker.helper_failed"}"#.to_string()
    });
    let mut stdout = std::io::stdout().lock();
    let _ = writeln!(stdout, "{line}");
    let _ = stdout.flush();
}

fn screen_error_code(error: ScreenError) -> String {
    match error {
        ScreenError::PermissionDenied => "error.color_picker.permission_denied",
        ScreenError::Unsupported => "error.color_picker.unsupported",
        ScreenError::CaptureFailed => "error.color_picker.capture_failed",
    }
    .to_string()
}

fn sample_is_fresh(captured_at: Instant, frozen: bool, now: Instant) -> bool {
    frozen || now.saturating_duration_since(captured_at) <= SAMPLE_MAX_AGE
}

fn run_helper(config: &StartConfig) -> bool {
    let session = match Session::start(SAMPLE_RADIUS) {
        Ok(session) => session,
        Err(error) => {
            eprintln!("flickdash: color picker capture failed: {error:?}");
            emit_event(&HelperEvent::Error {
                code: screen_error_code(error),
            });
            return false;
        }
    };
    let overlay = match flickdash_platform::screen_overlay::show() {
        Ok(overlay) => overlay,
        Err(error) => {
            session.stop();
            emit_event(&HelperEvent::Error {
                code: screen_error_code(error),
            });
            return false;
        }
    };
    run_session(&overlay, &session, config)
}

fn run_session(overlay: &Overlay, session: &Session, config: &StartConfig) -> bool {
    let format = ColorFormat::parse(&config.format).unwrap_or(ColorFormat::Hex);
    let acknowledgements = start_ack_reader();
    let mut state = PickerState::new(format).with_recent(
        config
            .recent
            .iter()
            .filter_map(|value| Rgb8::parse_hex(value)),
    );
    let mut latest_grid: Option<ColorGrid> = None;
    let mut latest_scene = None;
    let mut visual_visible = false;
    let mut copied_at: Option<Instant> = None;
    let mut last_sample: Option<(Instant, ScreenPoint)> = None;
    let mut hud_dirty = true;
    let deadline = Instant::now() + SESSION_LIMIT;

    loop {
        loop {
            match acknowledgements.try_recv() {
                Ok(HostMessage::Ack { ok: true }) => {
                    state.clipboard_written();
                    copied_at = Some(Instant::now());
                    hud_dirty = true;
                }
                Ok(HostMessage::Ack { ok: false }) => {
                    emit_event(&HelperEvent::Error {
                        code: "error.clipboard.write_failed".to_string(),
                    });
                    overlay.hide();
                    session.stop();
                    return false;
                }
                Ok(HostMessage::Start(_)) => break,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }

        while let Some(event) = overlay.try_next_event() {
            let Some(gesture) = gesture(event) else {
                continue;
            };
            if matches!(gesture, PickerGesture::Confirm) && latest_grid.is_none() {
                continue;
            }
            let outcome = state.apply(gesture);
            if !matches!(outcome, PickerOutcome::None) {
                hud_dirty = true;
            }
            match outcome {
                PickerOutcome::None => {}
                PickerOutcome::FormatChanged(format) => {
                    emit_event(&HelperEvent::Format {
                        format: format.key().to_string(),
                    });
                }
                PickerOutcome::Freeze(true) => match session.freeze() {
                    Ok(()) => {}
                    Err(error) => {
                        emit_event(&HelperEvent::Error {
                            code: screen_error_code(error),
                        });
                        overlay.hide();
                        session.stop();
                        return false;
                    }
                },
                PickerOutcome::Freeze(false) => session.resume(),
                PickerOutcome::RecentChanged(_) => {}
                PickerOutcome::Confirm(request) => {
                    emit_event(&HelperEvent::Commit {
                        format: request.format.key().to_string(),
                        rgb: request.color.to_hex(),
                    });
                }
                PickerOutcome::Cancel => {
                    emit_event(&HelperEvent::Cancelled);
                    overlay.hide();
                    session.stop();
                    return true;
                }
                PickerOutcome::Move(direction) => {
                    let (dx, dy) = match direction {
                        PickerDirection::Left => (-1, 0),
                        PickerDirection::Right => (1, 0),
                        PickerDirection::Up => (0, -1),
                        PickerDirection::Down => (0, 1),
                    };
                    let _ = session.move_pointer(dx, dy);
                }
            }
        }

        if state.copy_state() == CopyState::Selecting {
            match session.pointer() {
                None => {
                    latest_grid = None;
                    last_sample = None;
                    if visual_visible {
                        overlay.clear();
                        latest_scene = None;
                        visual_visible = false;
                    }
                }
                Some(_) => match session.latest_sample(SAMPLE_RADIUS) {
                    None => {
                        latest_grid = None;
                        last_sample = None;
                        if visual_visible {
                            overlay.clear();
                            latest_scene = None;
                            visual_visible = false;
                        }
                    }
                    Some(sample) => {
                        // Do not require sample.point to equal the latest
                        // pointer again: at 30 fps a moving mouse changes
                        // pixels between capture and poll, which starved the
                        // HUD until the pointer stopped.
                        if !sample_is_fresh(sample.captured_at, state.frozen(), Instant::now()) {
                            latest_grid = None;
                            last_sample = None;
                            if visual_visible {
                                overlay.clear();
                                latest_scene = None;
                                visual_visible = false;
                            }
                        } else if last_sample != Some((sample.captured_at, sample.point)) {
                            last_sample = Some((sample.captured_at, sample.point));
                            if let Some(grid) = ColorGrid::from_rgba(
                                sample.width,
                                sample.height,
                                &sample.rgba,
                                sample.hotspot_x,
                                sample.hotspot_y,
                            ) {
                                if let Some(center) = grid.center() {
                                    if state.update_reading(PickerReading {
                                        color: center,
                                        coordinate: PixelPoint {
                                            x: sample.point.x,
                                            y: sample.point.y,
                                        },
                                    }) {
                                        hud_dirty = true;
                                    }
                                    if latest_grid.as_ref() != Some(&grid) {
                                        latest_grid = Some(grid);
                                        hud_dirty = true;
                                    }
                                }
                            }
                        }
                    }
                },
            }
        }

        if hud_dirty {
            if let Some(grid) = latest_grid.as_ref() {
                if let Some(scene) = crate::color_picker_hud::build(&state, grid, &config.strings) {
                    if latest_scene.as_ref() != Some(&scene) {
                        overlay.update(scene.clone());
                        latest_scene = Some(scene);
                        visual_visible = true;
                    }
                }
            }
            hud_dirty = false;
        }

        if let Some(copied_at) = copied_at {
            if copied_at.elapsed() >= CONFIRM_SHOW {
                overlay.hide();
                session.stop();
                return true;
            }
            std::thread::sleep(POLL_INTERVAL);
            continue;
        }

        if Instant::now() >= deadline {
            eprintln!("flickdash: color picker timed out");
            break;
        }
        std::thread::sleep(POLL_INTERVAL);
    }

    emit_event(&HelperEvent::Cancelled);
    overlay.hide();
    session.stop();
    true
}

fn start_ack_reader() -> mpsc::Receiver<HostMessage> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(message) = serde_json::from_str::<HostMessage>(&line) else {
                break;
            };
            if !matches!(message, HostMessage::Ack { .. }) || sender.send(message).is_err() {
                break;
            }
        }
    });
    receiver
}

fn gesture(event: OverlayEvent) -> Option<PickerGesture> {
    if event == OverlayEvent::FocusLost {
        return Some(PickerGesture::Cancel);
    }
    match event {
        OverlayEvent::ButtonPressed {
            button: PointerButton::Left,
            ..
        } => Some(PickerGesture::Confirm),
        OverlayEvent::ButtonPressed {
            button: PointerButton::Right,
            ..
        } => Some(PickerGesture::Cancel),
        OverlayEvent::KeyPressed {
            key: PhysicalKey::Shift,
            repeat: false,
            modifiers,
        } if modifiers.shift && !modifiers.control && !modifiers.alt && !modifiers.command => {
            Some(PickerGesture::CycleFormat)
        }
        OverlayEvent::KeyPressed {
            key: PhysicalKey::Escape,
            repeat: false,
            modifiers,
        } if modifiers.none() => Some(PickerGesture::Cancel),
        OverlayEvent::KeyPressed {
            key: PhysicalKey::C | PhysicalKey::Enter,
            repeat: false,
            modifiers,
        } if modifiers.none() => Some(PickerGesture::Confirm),
        OverlayEvent::KeyPressed {
            key: PhysicalKey::Digit1,
            repeat: false,
            modifiers,
        } if modifiers.none() => Some(PickerGesture::SelectFormat(ColorFormat::Hex)),
        OverlayEvent::KeyPressed {
            key: PhysicalKey::Digit2,
            repeat: false,
            modifiers,
        } if modifiers.none() => Some(PickerGesture::SelectFormat(ColorFormat::Rgb)),
        OverlayEvent::KeyPressed {
            key: PhysicalKey::Digit3,
            repeat: false,
            modifiers,
        } if modifiers.none() => Some(PickerGesture::SelectFormat(ColorFormat::Hsl)),
        OverlayEvent::KeyPressed {
            key: PhysicalKey::Space,
            repeat: false,
            modifiers,
        } if modifiers.none() => Some(PickerGesture::ToggleFreeze),
        OverlayEvent::KeyPressed {
            key: PhysicalKey::Tab,
            repeat: false,
            modifiers,
        } if modifiers.none() => Some(PickerGesture::NextRecent),
        OverlayEvent::KeyPressed { key, modifiers, .. } if modifiers.none() => match key {
            PhysicalKey::W | PhysicalKey::ArrowUp => Some(PickerGesture::Move(PickerDirection::Up)),
            PhysicalKey::A | PhysicalKey::ArrowLeft => {
                Some(PickerGesture::Move(PickerDirection::Left))
            }
            PhysicalKey::S | PhysicalKey::ArrowDown => {
                Some(PickerGesture::Move(PickerDirection::Down))
            }
            PhysicalKey::D | PhysicalKey::ArrowRight => {
                Some(PickerGesture::Move(PickerDirection::Right))
            }
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_platform::screen_overlay::Modifiers;

    fn key(key: PhysicalKey, modifiers: Modifiers, repeat: bool) -> OverlayEvent {
        OverlayEvent::KeyPressed {
            key,
            modifiers,
            repeat,
        }
    }

    #[test]
    fn exact_keys_map_to_the_picker_actions() {
        let none = Modifiers::default();
        assert_eq!(
            gesture(key(PhysicalKey::C, none, false)),
            Some(PickerGesture::Confirm)
        );
        assert_eq!(
            gesture(key(PhysicalKey::Enter, none, false)),
            Some(PickerGesture::Confirm)
        );
        assert_eq!(
            gesture(key(PhysicalKey::Escape, none, false)),
            Some(PickerGesture::Cancel)
        );
        assert_eq!(
            gesture(key(PhysicalKey::Digit2, none, false)),
            Some(PickerGesture::SelectFormat(ColorFormat::Rgb))
        );
        assert_eq!(
            gesture(OverlayEvent::ButtonPressed {
                button: PointerButton::Right,
                modifiers: none,
            }),
            Some(PickerGesture::Cancel)
        );
        assert_eq!(
            gesture(key(PhysicalKey::Space, none, false)),
            Some(PickerGesture::ToggleFreeze)
        );
        assert_eq!(
            gesture(key(PhysicalKey::Tab, none, false)),
            Some(PickerGesture::NextRecent)
        );
    }

    #[test]
    fn modifier_and_repeat_keys_cannot_trigger_commands_or_formats() {
        let command = Modifiers {
            command: true,
            ..Modifiers::default()
        };
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        assert_eq!(gesture(key(PhysicalKey::C, command, false)), None);
        assert_eq!(gesture(key(PhysicalKey::Digit2, shift, false)), None);
        assert_eq!(
            gesture(key(PhysicalKey::C, Modifiers::default(), true)),
            None
        );
        assert_eq!(
            gesture(key(PhysicalKey::Shift, shift, false)),
            Some(PickerGesture::CycleFormat)
        );
        assert_eq!(gesture(key(PhysicalKey::Space, shift, false)), None);
        assert_eq!(
            gesture(key(PhysicalKey::Space, Modifiers::default(), true)),
            None
        );
        assert_eq!(
            gesture(key(PhysicalKey::Tab, Modifiers::default(), true)),
            None
        );
        assert_eq!(gesture(key(PhysicalKey::Shift, shift, true)), None);
        assert_eq!(
            gesture(key(
                PhysicalKey::Shift,
                Modifiers {
                    shift: true,
                    command: true,
                    ..Modifiers::default()
                },
                false
            )),
            None
        );
    }

    #[test]
    fn losing_focus_cancels_the_session() {
        assert_eq!(
            gesture(OverlayEvent::FocusLost),
            Some(PickerGesture::Cancel)
        );
    }

    #[test]
    fn old_live_samples_are_dropped_but_frozen_frame_samples_remain_usable() {
        let captured_at = Instant::now();
        let now = captured_at + SAMPLE_MAX_AGE;
        assert!(sample_is_fresh(captured_at, false, now));
        assert!(!sample_is_fresh(
            captured_at,
            false,
            now + Duration::from_millis(1)
        ));
        assert!(sample_is_fresh(
            captured_at,
            true,
            now + Duration::from_secs(60)
        ));
    }

    #[test]
    fn movement_allows_held_key_repeat_but_exact_modifiers_still_apply() {
        assert_eq!(
            gesture(key(PhysicalKey::W, Modifiers::default(), true)),
            Some(PickerGesture::Move(PickerDirection::Up))
        );
        assert_eq!(
            gesture(key(PhysicalKey::ArrowLeft, Modifiers::default(), true)),
            Some(PickerGesture::Move(PickerDirection::Left))
        );
        assert_eq!(
            gesture(key(
                PhysicalKey::D,
                Modifiers {
                    alt: true,
                    ..Modifiers::default()
                },
                false
            )),
            None
        );
    }
}
