use crate::config::Action;
use crate::traits::{InputSource, OutputSink};
use evdev::{EventSummary, EventType, InputEvent, KeyCode, SynchronizationCode};
use std::collections::HashMap;
use std::io;
use std::sync::{Arc, RwLock};

pub struct State {
    pub pressed_keys: HashMap<KeyCode, KeyCode>, // Physical -> Virtual
    pub active_layer: u8,
    pub layer_trigger_key: Option<KeyCode>,
}

pub struct RemapperEngine<I, O> {
    input: I,
    output: O,
    state: State,
    mappings: Arc<RwLock<HashMap<u8, HashMap<KeyCode, Action>>>>,
}

impl<I: InputSource, O: OutputSink> RemapperEngine<I, O> {
    pub fn new(
        input: I,
        output: O,
        mappings: Arc<RwLock<HashMap<u8, HashMap<KeyCode, Action>>>>,
    ) -> Self {
        Self {
            input,
            output,
            state: State {
                pressed_keys: HashMap::new(),
                active_layer: 0,
                layer_trigger_key: None,
            },
            mappings,
        }
    }

    pub fn step(&mut self) -> io::Result<()> {
        let events = self.input.fetch_events()?;
        for event in events {
            if let EventSummary::Key(_, physical_key, value) = event.destructure() {
                let mappings = self.mappings.read().unwrap();

                if value == 1 {
                    // Press
                    let action = mappings
                        .get(&self.state.active_layer)
                        .and_then(|m| m.get(&physical_key))
                        .or_else(|| {
                            if self.state.active_layer != 0 {
                                mappings.get(&0).and_then(|m| m.get(&physical_key))
                            } else {
                                None
                            }
                        });

                    match action {
                        Some(Action::Layer(l)) => {
                            if self.state.active_layer == 0 {
                                self.state.active_layer = *l;
                                self.state.layer_trigger_key = Some(physical_key);
                            }
                        }
                        Some(Action::Key(v)) => {
                            self.state.pressed_keys.insert(physical_key, *v);
                            self.output.emit(&[
                                InputEvent::new(EventType::KEY.0, v.0, 1),
                                InputEvent::new(
                                    EventType::SYNCHRONIZATION.0,
                                    SynchronizationCode::SYN_REPORT.0,
                                    0,
                                ),
                            ])?;
                        }
                        None => {
                            self.state.pressed_keys.insert(physical_key, physical_key);
                            self.output.emit(&[
                                InputEvent::new(EventType::KEY.0, physical_key.0, 1),
                                InputEvent::new(
                                    EventType::SYNCHRONIZATION.0,
                                    SynchronizationCode::SYN_REPORT.0,
                                    0,
                                ),
                            ])?;
                        }
                    }
                } else if value == 0 {
                    // Release
                    if Some(physical_key) == self.state.layer_trigger_key {
                        self.state.active_layer = 0;
                        self.state.layer_trigger_key = None;
                    }

                    if let Some(v) = self.state.pressed_keys.remove(&physical_key) {
                        self.output.emit(&[
                            InputEvent::new(EventType::KEY.0, v.0, 0),
                            InputEvent::new(
                                EventType::SYNCHRONIZATION.0,
                                SynchronizationCode::SYN_REPORT.0,
                                0,
                            ),
                        ])?;
                    }
                } else if value == 2 {
                    // Repeat
                    if let Some(v) = self.state.pressed_keys.get(&physical_key) {
                        self.output.emit(&[
                            InputEvent::new(EventType::KEY.0, v.0, 2),
                            InputEvent::new(
                                EventType::SYNCHRONIZATION.0,
                                SynchronizationCode::SYN_REPORT.0,
                                0,
                            ),
                        ])?;
                    }
                }
            }
        }
        Ok(())
    }

    pub fn cleanup(&mut self) -> io::Result<()> {
        if !self.state.pressed_keys.is_empty() {
            for v in self.state.pressed_keys.values() {
                self.output
                    .emit(&[InputEvent::new(EventType::KEY.0, v.0, 0)])?;
            }
            self.output.emit(&[InputEvent::new(
                EventType::SYNCHRONIZATION.0,
                SynchronizationCode::SYN_REPORT.0,
                0,
            )])?;
            self.state.pressed_keys.clear();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::{MockInputSource, MockOutputSink};

    #[test]
    fn test_remapping() {
        let mut mock_input = MockInputSource::new();
        let mut mock_output = MockOutputSink::new();

        mock_input
            .expect_fetch_events()
            .times(1)
            .returning(|| Ok(vec![InputEvent::new(EventType::KEY.0, KeyCode::KEY_A.0, 1)]));

        mock_output
            .expect_emit()
            .withf(|events| {
                events.len() == 2
                    && events[0].event_type() == EventType::KEY
                    && events[0].code() == KeyCode::KEY_B.0
                    && events[0].value() == 1
                    && events[1].event_type() == EventType::SYNCHRONIZATION
                    && events[1].code() == SynchronizationCode::SYN_REPORT.0
            })
            .times(1)
            .returning(|_| Ok(()));

        let mut layer0 = HashMap::new();
        layer0.insert(KeyCode::KEY_A, Action::Key(KeyCode::KEY_B));
        let mut mappings = HashMap::new();
        mappings.insert(0, layer0);
        let mappings = Arc::new(RwLock::new(mappings));

        let mut engine = RemapperEngine::new(mock_input, mock_output, mappings);
        engine.step().unwrap();

        assert_eq!(
            engine.state.pressed_keys.get(&KeyCode::KEY_A),
            Some(&KeyCode::KEY_B)
        );
    }

    #[test]
    fn test_no_mapping() {
        let mut mock_input = MockInputSource::new();
        let mut mock_output = MockOutputSink::new();

        mock_input
            .expect_fetch_events()
            .times(1)
            .returning(|| Ok(vec![InputEvent::new(EventType::KEY.0, KeyCode::KEY_C.0, 1)]));

        mock_output
            .expect_emit()
            .withf(|events| {
                events.len() == 2
                    && events[0].event_type() == EventType::KEY
                    && events[0].code() == KeyCode::KEY_C.0
                    && events[0].value() == 1
                    && events[1].event_type() == EventType::SYNCHRONIZATION
                    && events[1].code() == SynchronizationCode::SYN_REPORT.0
            })
            .times(1)
            .returning(|_| Ok(()));

        let mappings = Arc::new(RwLock::new(HashMap::new()));

        let mut engine = RemapperEngine::new(mock_input, mock_output, mappings);
        engine.step().unwrap();

        assert_eq!(
            engine.state.pressed_keys.get(&KeyCode::KEY_C),
            Some(&KeyCode::KEY_C)
        );
    }

    #[test]
    fn test_cleanup() {
        let mock_input = MockInputSource::new();
        let mut mock_output = MockOutputSink::new();

        mock_output
            .expect_emit()
            .withf(|events| {
                events.len() == 1
                    && events[0].event_type() == EventType::KEY
                    && events[0].code() == KeyCode::KEY_B.0
                    && events[0].value() == 0
            })
            .times(1)
            .returning(|_| Ok(()));

        mock_output
            .expect_emit()
            .withf(|events| {
                events.len() == 1
                    && events[0].event_type() == EventType::SYNCHRONIZATION
                    && events[0].code() == SynchronizationCode::SYN_REPORT.0
            })
            .times(1)
            .returning(|_| Ok(()));

        let mappings = Arc::new(RwLock::new(HashMap::new()));
        let mut engine = RemapperEngine::new(mock_input, mock_output, mappings);

        engine
            .state
            .pressed_keys
            .insert(KeyCode::KEY_A, KeyCode::KEY_B);

        engine.cleanup().unwrap();

        assert!(engine.state.pressed_keys.is_empty());
    }

    #[test]
    fn test_layered_mapping() {
        let mut mock_input = MockInputSource::new();
        let mut mock_output = MockOutputSink::new();

        // 1. Press Space (Layer 1 trigger)
        mock_input.expect_fetch_events().times(1).returning(|| {
            Ok(vec![InputEvent::new(
                EventType::KEY.0,
                KeyCode::KEY_SPACE.0,
                1,
            )])
        });
        // No output expected for layer trigger

        // 2. Press A while Space is held (should map to B)
        mock_input
            .expect_fetch_events()
            .times(1)
            .returning(|| Ok(vec![InputEvent::new(EventType::KEY.0, KeyCode::KEY_A.0, 1)]));

        mock_output
            .expect_emit()
            .withf(|events| {
                events.len() == 2 && events[0].code() == KeyCode::KEY_B.0 && events[0].value() == 1
            })
            .times(1)
            .returning(|_| Ok(()));

        let mut layer0 = HashMap::new();
        layer0.insert(KeyCode::KEY_SPACE, Action::Layer(1));
        let mut layer1 = HashMap::new();
        layer1.insert(KeyCode::KEY_A, Action::Key(KeyCode::KEY_B));

        let mut mappings = HashMap::new();
        mappings.insert(0, layer0);
        mappings.insert(1, layer1);
        let mappings = Arc::new(RwLock::new(mappings));

        let mut engine = RemapperEngine::new(mock_input, mock_output, mappings);

        // Step 1: Press Space
        engine.step().unwrap();
        assert_eq!(engine.state.active_layer, 1);
        assert_eq!(engine.state.layer_trigger_key, Some(KeyCode::KEY_SPACE));

        // Step 2: Press A
        engine.step().unwrap();
        assert_eq!(
            engine.state.pressed_keys.get(&KeyCode::KEY_A),
            Some(&KeyCode::KEY_B)
        );
    }

    #[test]
    fn test_layer_release() {
        let mut mock_input = MockInputSource::new();
        let mock_output = MockOutputSink::new();

        // Release Space
        mock_input.expect_fetch_events().times(1).returning(|| {
            Ok(vec![InputEvent::new(
                EventType::KEY.0,
                KeyCode::KEY_SPACE.0,
                0,
            )])
        });

        let mut layer0 = HashMap::new();
        layer0.insert(KeyCode::KEY_SPACE, Action::Layer(1));
        let mut mappings = HashMap::new();
        mappings.insert(0, layer0);
        let mappings = Arc::new(RwLock::new(mappings));

        let mut engine = RemapperEngine::new(mock_input, mock_output, mappings);

        // Press Space
        engine.state.active_layer = 1;
        engine.state.layer_trigger_key = Some(KeyCode::KEY_SPACE);

        engine.step().unwrap();

        assert_eq!(engine.state.active_layer, 0);
        assert_eq!(engine.state.layer_trigger_key, None);
    }

    #[test]
    fn test_layer_activation() {
        let mut mock_input = MockInputSource::new();
        let mock_output = MockOutputSink::new();

        // 1. Press Layer Trigger
        mock_input.expect_fetch_events().times(1).returning(|| {
            Ok(vec![InputEvent::new(
                EventType::KEY.0,
                KeyCode::KEY_CAPSLOCK.0,
                1,
            )])
        });

        // 2. Release Layer Trigger
        mock_input.expect_fetch_events().times(1).returning(|| {
            Ok(vec![InputEvent::new(
                EventType::KEY.0,
                KeyCode::KEY_CAPSLOCK.0,
                0,
            )])
        });

        let mut layer0 = HashMap::new();
        layer0.insert(KeyCode::KEY_CAPSLOCK, Action::Layer(1));
        let mut mappings = HashMap::new();
        mappings.insert(0, layer0);
        let mappings = Arc::new(RwLock::new(mappings));

        let mut engine = RemapperEngine::new(mock_input, mock_output, mappings);

        // Press
        engine.step().unwrap();
        assert_eq!(engine.state.active_layer, 1);
        assert_eq!(engine.state.layer_trigger_key, Some(KeyCode::KEY_CAPSLOCK));

        // Release
        engine.step().unwrap();
        assert_eq!(engine.state.active_layer, 0);
        assert_eq!(engine.state.layer_trigger_key, None);
    }

    #[test]
    fn test_layer_remapping() {
        let mut mock_input = MockInputSource::new();
        let mut mock_output = MockOutputSink::new();

        // 1. Press Layer Trigger
        mock_input.expect_fetch_events().times(1).returning(|| {
            Ok(vec![InputEvent::new(
                EventType::KEY.0,
                KeyCode::KEY_CAPSLOCK.0,
                1,
            )])
        });

        // 2. Press A (mapped to B in Layer 1)
        mock_input
            .expect_fetch_events()
            .times(1)
            .returning(|| Ok(vec![InputEvent::new(EventType::KEY.0, KeyCode::KEY_A.0, 1)]));

        mock_output
            .expect_emit()
            .withf(|events| events[0].code() == KeyCode::KEY_B.0 && events[0].value() == 1)
            .times(1)
            .returning(|_| Ok(()));

        let mut layer0 = HashMap::new();
        layer0.insert(KeyCode::KEY_CAPSLOCK, Action::Layer(1));
        let mut layer1 = HashMap::new();
        layer1.insert(KeyCode::KEY_A, Action::Key(KeyCode::KEY_B));

        let mut mappings = HashMap::new();
        mappings.insert(0, layer0);
        mappings.insert(1, layer1);
        let mappings = Arc::new(RwLock::new(mappings));

        let mut engine = RemapperEngine::new(mock_input, mock_output, mappings);

        engine.step().unwrap(); // Activate Layer 1
        engine.step().unwrap(); // Press A -> B

        assert_eq!(
            engine.state.pressed_keys.get(&KeyCode::KEY_A),
            Some(&KeyCode::KEY_B)
        );
    }

    #[test]
    fn test_layer_fallthrough() {
        let mut mock_input = MockInputSource::new();
        let mut mock_output = MockOutputSink::new();

        // 1. Press Layer Trigger
        mock_input.expect_fetch_events().times(1).returning(|| {
            Ok(vec![InputEvent::new(
                EventType::KEY.0,
                KeyCode::KEY_CAPSLOCK.0,
                1,
            )])
        });

        // 2. Press A (NOT mapped in Layer 1, but mapped in Layer 0 to B)
        mock_input
            .expect_fetch_events()
            .times(1)
            .returning(|| Ok(vec![InputEvent::new(EventType::KEY.0, KeyCode::KEY_A.0, 1)]));

        mock_output
            .expect_emit()
            .withf(|events| events[0].code() == KeyCode::KEY_B.0 && events[0].value() == 1)
            .times(1)
            .returning(|_| Ok(()));

        // 3. Press C (NOT mapped in Layer 1, NOT mapped in Layer 0 -> original)
        mock_input
            .expect_fetch_events()
            .times(1)
            .returning(|| Ok(vec![InputEvent::new(EventType::KEY.0, KeyCode::KEY_C.0, 1)]));

        mock_output
            .expect_emit()
            .withf(|events| events[0].code() == KeyCode::KEY_C.0 && events[0].value() == 1)
            .times(1)
            .returning(|_| Ok(()));

        let mut layer0 = HashMap::new();
        layer0.insert(KeyCode::KEY_CAPSLOCK, Action::Layer(1));
        layer0.insert(KeyCode::KEY_A, Action::Key(KeyCode::KEY_B));

        let layer1 = HashMap::new();
        // A is NOT in Layer 1

        let mut mappings = HashMap::new();
        mappings.insert(0, layer0);
        mappings.insert(1, layer1);
        let mappings = Arc::new(RwLock::new(mappings));

        let mut engine = RemapperEngine::new(mock_input, mock_output, mappings);

        engine.step().unwrap(); // Activate Layer 1
        engine.step().unwrap(); // Press A -> B (fallthrough to Layer 0)
        engine.step().unwrap(); // Press C -> C (fallthrough to original)

        assert_eq!(
            engine.state.pressed_keys.get(&KeyCode::KEY_A),
            Some(&KeyCode::KEY_B)
        );
        assert_eq!(
            engine.state.pressed_keys.get(&KeyCode::KEY_C),
            Some(&KeyCode::KEY_C)
        );
    }

    #[test]
    fn test_layer_consistency() {
        let mut mock_input = MockInputSource::new();
        let mut mock_output = MockOutputSink::new();

        // 1. Press Layer Trigger
        mock_input.expect_fetch_events().times(1).returning(|| {
            Ok(vec![InputEvent::new(
                EventType::KEY.0,
                KeyCode::KEY_CAPSLOCK.0,
                1,
            )])
        });

        // 2. Press A (mapped to B in Layer 1)
        mock_input
            .expect_fetch_events()
            .times(1)
            .returning(|| Ok(vec![InputEvent::new(EventType::KEY.0, KeyCode::KEY_A.0, 1)]));

        mock_output
            .expect_emit()
            .withf(|events| events[0].code() == KeyCode::KEY_B.0 && events[0].value() == 1)
            .times(1)
            .returning(|_| Ok(()));

        // 3. Release Layer Trigger
        mock_input.expect_fetch_events().times(1).returning(|| {
            Ok(vec![InputEvent::new(
                EventType::KEY.0,
                KeyCode::KEY_CAPSLOCK.0,
                0,
            )])
        });

        // 4. Release A (should emit B release, even if A is mapped differently in Layer 0)
        mock_input
            .expect_fetch_events()
            .times(1)
            .returning(|| Ok(vec![InputEvent::new(EventType::KEY.0, KeyCode::KEY_A.0, 0)]));

        mock_output
            .expect_emit()
            .withf(|events| events[0].code() == KeyCode::KEY_B.0 && events[0].value() == 0)
            .times(1)
            .returning(|_| Ok(()));

        let mut layer0 = HashMap::new();
        layer0.insert(KeyCode::KEY_CAPSLOCK, Action::Layer(1));
        layer0.insert(KeyCode::KEY_A, Action::Key(KeyCode::KEY_X)); // A is X in layer 0

        let mut layer1 = HashMap::new();
        layer1.insert(KeyCode::KEY_A, Action::Key(KeyCode::KEY_B));

        let mut mappings = HashMap::new();
        mappings.insert(0, layer0);
        mappings.insert(1, layer1);
        let mappings = Arc::new(RwLock::new(mappings));

        let mut engine = RemapperEngine::new(mock_input, mock_output, mappings);

        engine.step().unwrap(); // Press CapsLock
        engine.step().unwrap(); // Press A -> B
        engine.step().unwrap(); // Release CapsLock
        engine.step().unwrap(); // Release A -> B
    }

    #[test]
    fn test_layer_switch_blocked() {
        let mut mock_input = MockInputSource::new();
        let mock_output = MockOutputSink::new();

        // 1. Press Layer 1 Trigger
        mock_input.expect_fetch_events().times(1).returning(|| {
            Ok(vec![InputEvent::new(
                EventType::KEY.0,
                KeyCode::KEY_CAPSLOCK.0,
                1,
            )])
        });

        // 2. Press Layer 2 Trigger (while Layer 1 is active)
        mock_input.expect_fetch_events().times(1).returning(|| {
            Ok(vec![InputEvent::new(
                EventType::KEY.0,
                KeyCode::KEY_LEFTSHIFT.0,
                1,
            )])
        });

        // No output expected, and no layer change expected (stays on Layer 1)

        let mut layer0 = HashMap::new();
        layer0.insert(KeyCode::KEY_CAPSLOCK, Action::Layer(1));
        layer0.insert(KeyCode::KEY_LEFTSHIFT, Action::Layer(2));

        let mut mappings = HashMap::new();
        mappings.insert(0, layer0);
        mappings.insert(1, HashMap::new());
        mappings.insert(2, HashMap::new());
        let mappings = Arc::new(RwLock::new(mappings));

        let mut engine = RemapperEngine::new(mock_input, mock_output, mappings);

        engine.step().unwrap(); // Activate Layer 1
        assert_eq!(engine.state.active_layer, 1);

        engine.step().unwrap(); // Try to activate Layer 2
        assert_eq!(engine.state.active_layer, 1); // Still Layer 1
    }
}
