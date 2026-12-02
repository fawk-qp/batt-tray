#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    Mouse = 0,
    Keyboard = 1,
    Headphones = 2,
    Unknown = 3,
}

#[derive(Clone, Default)]
pub struct DeviceEntry {
    pub key: String,
    pub name: String,
    pub container_id: String,
    pub bth_addr: u64,
    pub percent: i32,
    pub charging: bool,
    pub active_audio: bool,
    pub connected: bool,
}

#[derive(Clone, Default)]
pub struct DeviceState {
    pub name: String,
    pub percent: i32,
    pub online: bool,
    pub charging: bool,
    pub items: Vec<DeviceEntry>,
}

pub struct SlotSpec {
    pub kind: DeviceKind,
    pub uid: u32,
    pub label: &'static str,
    pub glyph: u16,
}

pub const SLOT_SPECS: [SlotSpec; 3] = [
    SlotSpec { kind: DeviceKind::Mouse,      uid: 1001, label: "Мышь",       glyph: 0xE962 },
    SlotSpec { kind: DeviceKind::Keyboard,   uid: 1002, label: "Клавиатура", glyph: 0xE765 },
    SlotSpec { kind: DeviceKind::Headphones, uid: 1003, label: "Наушники",   glyph: 0xE7F6 },
];

pub fn sanitize_device_text(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|&c| {
            !c.is_control()
                && !(c == '\u{061C}'
                    || ('\u{200B}'..='\u{200F}').contains(&c)
                    || ('\u{202A}'..='\u{202E}').contains(&c)
                    || ('\u{2066}'..='\u{2069}').contains(&c)
                    || c == '\u{FEFF}')
        })
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn clean_device_name(raw: &str) -> String {
    let mut s = sanitize_device_text(raw, 80);
    const SUFFIXES: [&str; 6] = [
        "hands-free ag audio",
        "hands-free ag",
        "hands-free audio",
        "hands-free",
        "avrcp transport",
        "stereo",
    ];
    let mut changed = true;
    while changed {
        changed = false;
        let low = s.to_lowercase();
        for suf in SUFFIXES {
            if low.ends_with(suf) && s.len() >= suf.len() {
                let cut = s.len() - suf.len();
                if s.is_char_boundary(cut) {
                    s.truncate(cut);
                    s = s.trim().trim_end_matches(['-', ':', '–']).trim().to_string();
                    changed = true;
                    break;
                }
            }
        }
    }
    sanitize_device_text(&s, 64)
}

pub fn names_match_audio(dev_name: &str, audio_endpoint_name: &str) -> bool {
    let dev = clean_device_name(dev_name).to_lowercase();
    let audio = clean_device_name(audio_endpoint_name).to_lowercase();
    if dev.chars().count() < 4 || audio.chars().count() < 4 {
        return false;
    }
    if audio.contains(&dev) || dev.contains(&audio) {
        return true;
    }
    if let (Some(open), Some(close)) = (audio.find('('), audio.rfind(')')) {
        if close > open + 1 {
            let inner = clean_device_name(&audio[open + 1..close]).to_lowercase();
            if inner.chars().count() >= 4 && (dev.contains(&inner) || inner.contains(&dev)) {
                return true;
            }
        }
    }
    false
}

pub fn classify_device(name: &str, pnp_class: &str, cod: u32) -> DeviceKind {
    let low = name.to_lowercase();
    for skip in ["gamepad", "controller", "xbox", "dualsense", "dualshock", "joystick", "joy-con"] {
        if low.contains(skip) {
            return DeviceKind::Unknown;
        }
    }

    if cod != 0 {
        let major = (cod >> 8) & 0x1F;
        if major == 0x04 {
            return DeviceKind::Headphones;
        }
        if major == 0x05 {
            if (cod & 0x80) != 0 {
                return DeviceKind::Mouse;
            }
            if (cod & 0x40) != 0 {
                return DeviceKind::Keyboard;
            }
        }
    }

    for kw in [
        "keyboard", "kbd", "keychron", "nuphy", "akko", "wooting", "anne pro", "rk61", "rk84",
        "mx keys", "k380", "k780", "g915", "g715", "apex pro", "blackwidow", "huntsman",
        "magic keyboard", "aula f", "клавиатур",
    ] {
        if low.contains(kw) {
            return DeviceKind::Keyboard;
        }
    }

    for kw in [
        "mouse", "mx master", "mx anywhere", "g pro", "superlight", "g305", "g304", "g502",
        "viper", "deathadder", "basilisk", "orochi", "aerox", "lamzu", "pulsar",
        "attack shark", "vgn", "vxe r1", "vxe mad", "atk f1", "atk x1", "atk a9",
        "zaopin", "scyrox", "dareu a950", "m720", "m650", "pebble", "trackball", "мышь",
    ] {
        if low.contains(kw) {
            return DeviceKind::Mouse;
        }
    }

    for kw in [
        "headphone", "headset", "earbud", "earphone", "airpods", "buds", "pods", "hands-free",
        "wh-1000", "wf-1000", "jbl", "marshall", "bose", "qc35", "qc45", "sennheiser",
        "momentum", "beats", "barracuda", "blackshark", "arctis", "cloud", "g733", "g435",
        "freebuds", "soundcore", "anker", "edifier", "sony", "наушник", "гарнитур",
    ] {
        if low.contains(kw) {
            return DeviceKind::Headphones;
        }
    }

    let cls = pnp_class.to_lowercase();
    if cls == "mouse" {
        return DeviceKind::Mouse;
    }
    if cls == "keyboard" {
        return DeviceKind::Keyboard;
    }
    if cls == "audioendpoint" || cls == "media" {
        return DeviceKind::Headphones;
    }

    DeviceKind::Unknown
}

pub fn store_candidate(out: &mut [DeviceState; 3], kind: DeviceKind, mut entry: DeviceEntry) {
    if kind == DeviceKind::Unknown || !(0..=100).contains(&entry.percent) {
        return;
    }
    entry.name = clean_device_name(&entry.name);
    entry.container_id = sanitize_device_text(&entry.container_id.to_lowercase(), 48);
    let norm = entry.name.to_lowercase();
    entry.key = if !entry.container_id.is_empty() {
        entry.container_id.clone()
    } else {
        norm.clone()
    };
    if entry.key.is_empty() {
        return;
    }

    let items = &mut out[kind as usize].items;
    for existing in items.iter_mut() {
        let same_cid = !entry.container_id.is_empty() && entry.container_id == existing.container_id;
        let same_name = !norm.is_empty() && norm == existing.name.to_lowercase();
        if same_cid || same_name {
            existing.active_audio |= entry.active_audio;
            existing.connected |= entry.connected;
            existing.charging |= entry.charging;
            if entry.bth_addr != 0 && existing.bth_addr == 0 {
                existing.bth_addr = entry.bth_addr;
            }
            if existing.name.is_empty() && !entry.name.is_empty() {
                existing.name = entry.name;
            }
            if existing.key.is_empty() {
                existing.key = entry.key;
            }
            return;
        }
    }
    if items.len() >= 16 {
        return;
    }
    items.push(entry);
}

pub fn finalize_devices(out: &mut [DeviceState; 3]) {
    for slot in out.iter_mut() {
        if slot.items.is_empty() {
            slot.online = false;
            slot.percent = -1;
            slot.charging = false;
            slot.name.clear();
            continue;
        }
        slot.items.sort_by(|a, b| {
            b.active_audio.cmp(&a.active_audio).then(b.connected.cmp(&a.connected))
        });
        slot.online = true;
        slot.name = slot.items[0].name.clone();
        slot.percent = slot.items[0].percent;
        slot.charging = slot.items[0].charging;
    }
}

fn slot_id(index: usize) -> &'static str {
    ["mouse", "keyboard", "headphones"][index]
}

fn slot_display_name(index: usize) -> &'static str {
    ["Mouse", "Keyboard", "Headphones"][index]
}

fn state_matches_filter(index: usize, state: &DeviceState, filter: Option<&str>) -> bool {
    let Some(raw_filter) = filter else {
        return true;
    };
    let needle = raw_filter.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    slot_id(index).contains(&needle) || state.name.to_lowercase().contains(&needle)
}

fn escape_json(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\u{08}' => escaped.push_str("\\b"),
            '\u{0C}' => escaped.push_str("\\f"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            ch if ch <= '\u{1F}' || ch.is_control() => {
                escaped.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => escaped.push(ch),
        }
    }
    escaped
}

pub fn format_json(states: &[DeviceState; 3], filter: Option<&str>) -> String {
    let mut output = String::from("{\"devices\":[");
    let mut first = true;
    for (index, state) in states.iter().enumerate() {
        if !state_matches_filter(index, state, filter) {
            continue;
        }
        if !first {
            output.push(',');
        }
        first = false;
        output.push_str("{\"slot\":\"");
        output.push_str(slot_id(index));
        output.push_str("\",\"name\":\"");
        output.push_str(&escape_json(&state.name));
        output.push_str("\",\"percent\":");
        if state.online && (0..=100).contains(&state.percent) {
            output.push_str(&state.percent.to_string());
        } else {
            output.push_str("null");
        }
        output.push_str(",\"online\":");
        output.push_str(if state.online { "true" } else { "false" });
        output.push_str(",\"charging\":");
        output.push_str(if state.charging { "true" } else { "false" });
        output.push('}');
    }
    output.push_str("]}");
    output
}

pub fn format_text(states: &[DeviceState; 3], filter: Option<&str>) -> String {
    let mut lines = Vec::new();
    for (index, state) in states.iter().enumerate() {
        if !state_matches_filter(index, state, filter) {
            continue;
        }
        if !state.online {
            lines.push(format!("{}: offline", slot_id(index)));
            continue;
        }
        let name = if state.name.is_empty() {
            slot_display_name(index)
        } else {
            &state.name
        };
        let percent = if (0..=100).contains(&state.percent) {
            format!("{}%", state.percent)
        } else {
            "unknown battery".to_string()
        };
        lines.push(format!(
            "{}: {} | {} | online | {}",
            slot_id(index),
            name,
            percent,
            if state.charging { "charging" } else { "discharging" }
        ));
    }
    if lines.is_empty() {
        "No devices match the filter.".to_string()
    } else {
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo_states() -> [DeviceState; 3] {
        let mut states: [DeviceState; 3] = Default::default();
        states[0].name = "Razer Viper".to_string();
        states[0].percent = 87;
        states[0].online = true;
        states[0].charging = false;
        states[2].name = "AirPods 🎧".to_string();
        states[2].percent = 55;
        states[2].online = true;
        states[2].charging = true;
        states
    }

    #[test]
    fn json_has_stable_schema_and_offline_null_percent() {
        let json = format_json(&demo_states(), None);
        assert_eq!(
            json,
            "{\"devices\":["
                .to_string()
                + "{\"slot\":\"mouse\",\"name\":\"Razer Viper\",\"percent\":87,\"online\":true,\"charging\":false},"
                + "{\"slot\":\"keyboard\",\"name\":\"\",\"percent\":null,\"online\":false,\"charging\":false},"
                + "{\"slot\":\"headphones\",\"name\":\"AirPods 🎧\",\"percent\":55,\"online\":true,\"charging\":true}"
                + "]}"
        );
    }

    #[test]
    fn json_escapes_control_characters_without_losing_unicode() {
        assert_eq!(
            escape_json("quote\" backslash\\ newline\n tab\t ctrl\u{1} 🎧"),
            "quote\\\" backslash\\\\ newline\\n tab\\t ctrl\\u0001 🎧"
        );
    }

    #[test]
    fn filter_matches_slot_and_name_case_insensitively() {
        let states = demo_states();
        assert!(format_json(&states, Some("VIPER")).contains("Razer Viper"));
        assert!(format_json(&states, Some("KEYBOARD")).contains("\"slot\":\"keyboard\""));
        assert!(format_json(&states, Some("pods")).contains("AirPods"));
        assert_eq!(format_json(&states, Some("missing")), "{\"devices\":[]}");
    }

    #[test]
    fn private_device_identifiers_never_reach_json() {
        let mut states = demo_states();
        states[0].items.push(DeviceEntry {
            key: "private-key".to_string(),
            name: "Razer Viper".to_string(),
            container_id: "private-container".to_string(),
            bth_addr: 0xAABBCCDDEEFF,
            percent: 87,
            charging: false,
            active_audio: false,
            connected: true,
        });

        let json = format_json(&states, None);
        assert!(!json.contains("private-key"));
        assert!(!json.contains("private-container"));
        assert!(!json.contains("AABBCCDDEEFF"));
        assert!(!json.contains("187723572702975"));
    }

    #[test]
    fn text_snapshots_are_readable_and_filter_empty_results() {
        let text = format_text(&demo_states(), None);
        assert!(text.contains("mouse: Razer Viper | 87% | online | discharging"));
        assert!(text.contains("keyboard: offline"));
        assert!(text.contains("headphones: AirPods 🎧 | 55% | online | charging"));
        assert_eq!(format_text(&demo_states(), Some("missing")), "No devices match the filter.");
    }
}
