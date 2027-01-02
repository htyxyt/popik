use crate::i18n::Msg;
use serde::{Deserialize, Serialize};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
pub const WAKE: usize = 0;
pub const LOCATE: usize = 1;
pub const STAR: usize = 2;
pub const RENAME: usize = 3;
pub const COPY_PATH: usize = 4;
pub const JUMP: usize = 5;
pub const SETTINGS: usize = 6;
pub const PROPERTIES: usize = 7;
pub const MENU: usize = 8;
pub const PIN: usize = 9;
pub const LABELS: [Msg; 10] = [
    Msg::ToggleSearch,
    Msg::Locate,
    Msg::ToggleStar,
    Msg::Rename,
    Msg::CopyPath,
    Msg::JumpMenu,
    Msg::ShowSettings,
    Msg::Properties,
    Msg::ShowResultMenu,
    Msg::TogglePin,
];
const FIXED: &[(Msg, Msg, &str)] = &[
    (Msg::OpenSelected, Msg::MainSearch, "Enter"),
    (Msg::HideSearch, Msg::MainSearch, "Esc"),
    (Msg::SelectResults, Msg::InSearch, "↑ / ↓"),
    (Msg::PageResults, Msg::InSearch, "PgUp / PgDn"),
    (Msg::EdgeResults, Msg::InSearch, "Home / End"),
    (Msg::EditEdges, Msg::InSearch, "Ctrl + Home / End"),
    (Msg::CycleCategories, Msg::InSearch, "Tab / Shift + Tab"),
    (Msg::FixedMenu, Msg::InSearch, "Menu / →"),
];
pub const ROWS: usize = LABELS.len() + FIXED.len();

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Chord(pub u32, pub u16);
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "SavedKeys", into = "SavedKeys")]
pub struct Keys {
    pub bindings: [Chord; LABELS.len()],
}

// Bare lists predate the object format and include retired commands.
#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum SavedKeys {
    Current {
        bindings: Vec<Chord>,
        pin: Option<Chord>,
    },
    Legacy(Vec<Chord>),
}
// Keep nine entries in bindings so older versions can still read the profile.
impl From<Keys> for SavedKeys {
    fn from(keys: Keys) -> Self {
        Self::Current {
            bindings: keys.bindings[..PIN].to_vec(),
            pin: Some(keys.bindings[PIN]),
        }
    }
}
impl TryFrom<SavedKeys> for Keys {
    type Error = &'static str;
    fn try_from(saved: SavedKeys) -> Result<Self, Self::Error> {
        let mut keys = Self::default();
        let preserved = match saved {
            SavedKeys::Current { bindings, pin }
                if bindings.len() == PIN || bindings.len() == JUMP =>
            {
                keys.bindings[..bindings.len()].copy_from_slice(&bindings);
                if let Some(pin) = pin {
                    keys.bindings[PIN] = pin;
                    LABELS.len()
                } else {
                    bindings.len()
                }
            }
            SavedKeys::Current { .. } => return Err("Invalid shortcut list"),
            SavedKeys::Legacy(old) => match old.as_slice() {
                [wake, locate, star, _, rename, copy] => {
                    keys.bindings[..JUMP].copy_from_slice(&[*wake, *locate, *star, *rename, *copy]);
                    JUMP
                }
                [wake, locate, star, _] | [wake, locate, star, _, _] => {
                    keys.bindings[..RENAME].copy_from_slice(&[*wake, *locate, *star]);
                    RENAME
                }
                _ => return Err("Invalid shortcut list"),
            },
        };
        for i in preserved..LABELS.len() {
            if keys.bindings[..preserved].contains(&keys.bindings[i]) {
                keys.bindings[i] = Chord(0, 0);
            }
        }
        // Replace the retired default without displacing any existing Ctrl+O.
        if keys.bindings[MENU] == Chord(MOD_SHIFT, VK_F10) {
            keys.bindings[MENU] = Self::default().bindings[MENU];
            if keys.bindings[..MENU].contains(&keys.bindings[MENU])
                || keys.bindings[PIN] == keys.bindings[MENU]
            {
                keys.bindings[MENU] = Chord(0, 0);
            }
        }
        Ok(keys)
    }
}
#[test]
fn old_shortcuts_drop_only_retired_actions() {
    let keys: Keys = serde_json::from_str("[[1,32],[2,13],[2,68],[2,188],[0,116]]").unwrap();
    assert_eq!(keys.bindings[WAKE], Chord(MOD_ALT, VK_SPACE));
    assert!(!keys.bindings.contains(&Chord(0, VK_F5)));
    assert!(!keys.bindings[..JUMP].contains(&Chord(MOD_CONTROL, VK_OEM_COMMA)));
    let custom: Keys =
        serde_json::from_str("[[1,192],[2,13],[2,68],[2,188],[0,117],[6,80]]").unwrap();
    assert_eq!(custom.bindings[WAKE], Chord(MOD_ALT, VK_OEM_3));
    assert_eq!(custom.bindings[RENAME], Chord(0, VK_F6));
    assert_eq!(
        custom.bindings[COPY_PATH],
        Chord(MOD_CONTROL | MOD_SHIFT, VK_P)
    );
    for k in [keys, custom, Keys::default()] {
        assert!(k.valid());
        assert_eq!(
            serde_json::from_str::<Keys>(&serde_json::to_string(&k).unwrap()).unwrap(),
            k
        );
    }
}
impl Default for Keys {
    fn default() -> Self {
        Self {
            bindings: [
                Chord(MOD_ALT, VK_F),
                Chord(MOD_CONTROL, VK_RETURN),
                Chord(MOD_CONTROL, VK_D),
                Chord(0, VK_F2),
                Chord(MOD_CONTROL | MOD_SHIFT, VK_C),
                Chord(MOD_CONTROL, VK_G),
                Chord(MOD_CONTROL, VK_OEM_COMMA),
                Chord(MOD_ALT, VK_RETURN),
                Chord(MOD_CONTROL, VK_O),
                Chord(MOD_CONTROL, VK_T),
            ],
        }
    }
}
impl Chord {
    pub fn from_hotkey(param: isize) -> Self {
        Self(
            (param as u32 & 0xffff) & !MOD_NOREPEAT,
            (param as u32 >> 16) as u16,
        )
    }
    pub fn label(self) -> String {
        let mut parts = Vec::new();
        for (flag, s) in [
            (MOD_CONTROL, "Ctrl"),
            (MOD_ALT, "Alt"),
            (MOD_SHIFT, "Shift"),
        ] {
            if self.0 & flag != 0 {
                parts.push(s.to_owned());
            }
        }
        parts.push(match self.1 {
            0 => "—".into(),
            VK_OEM_3 => "`".into(),
            VK_SPACE => "Space".into(),
            VK_RETURN => "Enter".into(),
            VK_OEM_COMMA => ",".into(),
            VK_OEM_PERIOD => ".".into(),
            VK_F1..=VK_F11 => format!("F{}", self.1 - VK_F1 + 1),
            VK_A..=VK_Z | VK_0..=VK_9 => (self.1 as u8 as char).to_string(),
            _ => "?".into(),
        });
        parts.join(" + ")
    }
}
impl Keys {
    pub fn row(&self, i: usize) -> (Msg, Msg, String) {
        if i >= LABELS.len() {
            let (label, scope, key) = FIXED[i - LABELS.len()];
            return (label, scope, key.into());
        }
        let scope = match i {
            WAKE => Msg::Global,
            PIN => Msg::MainSearch,
            JUMP => Msg::DialogScope,
            _ => Msg::InSearch,
        };
        (LABELS[i], scope, self.bindings[i].label())
    }

    pub fn search_action(&self, chord: Chord) -> Option<usize> {
        self.bindings
            .iter()
            .position(|&c| c == chord && c.1 != 0)
            .filter(|&i| !matches!(i, WAKE | JUMP))
    }

    pub fn assign(&mut self, i: usize, c: Chord) -> Result<(), &'static str> {
        if i >= LABELS.len()
            || c.1 == 0
            || c.0 & !(MOD_CONTROL | MOD_ALT | MOD_SHIFT) != 0
            || c.label().contains('?')
            || c.0 & (MOD_CONTROL | MOD_ALT) == 0 && !(VK_F1..=VK_F11).contains(&c.1)
        {
            return Err(Msg::KeyRule.text());
        }
        if c == Chord(MOD_ALT, VK_F4)
            || c == Chord(MOD_SHIFT, VK_F10)
            || c.0 == MOD_CONTROL && matches!(c.1, VK_C | VK_V | VK_X | VK_A | VK_Z)
        {
            return Err(Msg::Reserved.text());
        }
        if self
            .bindings
            .iter()
            .enumerate()
            .any(|(j, k)| i != j && *k == c)
        {
            return Err(Msg::KeyUsed.text());
        }
        self.bindings[i] = c;
        Ok(())
    }
    pub fn valid(mut self) -> bool {
        self.bindings.into_iter().enumerate().all(|(i, c)| {
            (i >= RENAME && i != JUMP && c == Chord(0, 0)) || self.assign(i, c).is_ok()
        })
    }
}
#[test]
fn single_press_keys_and_legacy_conflicts() {
    let mut keys = Keys::default();
    assert_eq!(keys.bindings[WAKE].label(), "Alt + F");
    keys.assign(WAKE, Chord(MOD_CONTROL, VK_OEM_3)).unwrap();
    assert_eq!(keys.bindings[WAKE].label(), "Ctrl + `");
    for k in [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN] {
        assert!(keys.assign(WAKE, Chord(MOD_CONTROL, k)).is_err());
    }
    let old: Keys = serde_json::from_str("[[3,32],[0,113],[6,67],[2,188]]").unwrap();
    assert!(old.valid());
    assert_eq!(old.bindings[WAKE], Chord(MOD_CONTROL | MOD_ALT, VK_SPACE));
    assert_eq!(&old.bindings[RENAME..JUMP], &[Chord(0, 0); 2]);
}

#[test]
fn shortcut_validation() {
    let mut keys = Keys::default();
    assert!(keys.valid());
    assert!(keys.assign(WAKE, Chord(0, VK_D)).is_err());
    assert!(keys.assign(WAKE, keys.bindings[STAR]).is_err());
    keys.assign(WAKE, Chord(MOD_ALT, VK_SPACE)).unwrap();
    assert_eq!(keys.bindings[WAKE].label(), "Alt + Space");
}

#[test]
fn added_bindings_preserve_previous_choices_and_respect_scope() {
    let mut keys: Keys =
        serde_json::from_str(r#"{"bindings":[[1,70],[2,13],[2,188],[0,113],[1,13]]}"#).unwrap();
    assert!(keys.valid());
    assert_eq!(keys.bindings[SETTINGS], Chord(0, 0));
    assert_eq!(keys.bindings[PROPERTIES], Chord(0, 0));
    assert_eq!(
        keys.search_action(Chord(MOD_ALT, VK_RETURN)),
        Some(COPY_PATH)
    );
    let previous = keys.bindings[JUMP];
    assert!(keys.assign(LOCATE, previous).is_err());
    keys.assign(JUMP, Chord(MOD_CONTROL, VK_J)).unwrap();
    assert_eq!(keys.search_action(keys.bindings[JUMP]), None);
    keys.assign(LOCATE, previous).unwrap();
    assert_eq!(keys.search_action(previous), Some(LOCATE));
    assert_eq!(keys.row(JUMP).2, "Ctrl + J");
    assert_eq!(
        serde_json::from_str::<Keys>(&serde_json::to_string(&keys).unwrap()).unwrap(),
        keys
    );
}

#[test]
fn retire_default_menu_chord_and_keep_custom_choices() {
    let mut old = Keys::default();
    old.bindings[MENU] = Chord(MOD_SHIFT, VK_F10);
    old.bindings[WAKE] = Chord(MOD_ALT, VK_P);
    let migrated: Keys = serde_json::from_slice(&serde_json::to_vec(&old).unwrap()).unwrap();
    assert_eq!(migrated.search_action(Chord(MOD_CONTROL, VK_O)), Some(MENU));
    assert_eq!(migrated.bindings[WAKE], old.bindings[WAKE]);
    assert_eq!(migrated.search_action(old.bindings[MENU]), None);
    let labels: Vec<_> = (0..ROWS).map(|i| migrated.row(i).2).collect();
    assert!(labels.contains(&"Menu / →".to_owned()));
    let prior: Keys = serde_json::from_str(
        r#"{"bindings":[[1,70],[2,13],[2,68],[0,113],[6,67],[2,71],[2,188],[1,13],[4,121]]}"#,
    )
    .unwrap();
    assert_eq!(prior, Keys::default());
    assert_eq!(prior.search_action(Chord(MOD_CONTROL, VK_T)), Some(PIN));
    old.bindings[LOCATE] = Chord(MOD_CONTROL, VK_O);
    let conflict: Keys = serde_json::from_slice(&serde_json::to_vec(&old).unwrap()).unwrap();
    assert!(conflict.valid());
    assert_eq!(
        conflict.search_action(Chord(MOD_CONTROL, VK_O)),
        Some(LOCATE)
    );
    assert_eq!(conflict.bindings[MENU], Chord(0, 0));
    assert!(!labels.iter().any(|s| s.contains("F10") || s == "Ctrl + F"));
}

#[test]
fn every_binding_round_trips_and_obeys_its_scope() {
    let original = Keys::default();
    let mut custom = original;
    for i in 0..LABELS.len() {
        custom
            .assign(i, Chord(MOD_ALT | MOD_SHIFT, VK_F1 + i as u16))
            .unwrap();
    }
    let loaded: Keys = serde_json::from_slice(&serde_json::to_vec(&custom).unwrap()).unwrap();
    assert_eq!(loaded, custom);
    assert!(loaded.valid());
    for (i, chord) in loaded.bindings.into_iter().enumerate() {
        assert_eq!(loaded.row(i).2, chord.label());
        assert_eq!(loaded.search_action(original.bindings[i]), None);
        assert_eq!(
            loaded.search_action(chord),
            (!matches!(i, WAKE | JUMP)).then_some(i)
        );
        for flags in [0, MOD_NOREPEAT] {
            let param = ((chord.1 as u32) << 16 | chord.0 | flags) as isize;
            assert_eq!(Chord::from_hotkey(param), chord);
        }
    }
}
