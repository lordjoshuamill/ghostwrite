//! Emoji shortcuts: type :fire: and a space, and it becomes 🔥.

/// Shortcode names (without colons) and their emoji. The common ones from
/// Slack, GitHub and Discord, so the names you already know work. Each emoji
/// is a single character, so one Backspace removes it when a fix is undone.
const TABLE: &[(&str, &str)] = &[
    ("smile", "😄"), ("smiley", "😃"), ("grin", "😁"), ("grinning", "😀"), ("joy", "😂"), ("rofl", "🤣"),
    ("laughing", "😆"), ("sweat_smile", "😅"), ("wink", "😉"), ("blush", "😊"), ("slightly_smiling_face", "🙂"),
    ("upside_down_face", "🙃"), ("innocent", "😇"), ("heart_eyes", "😍"), ("star_struck", "🤩"), ("kissing_heart", "😘"),
    ("yum", "😋"), ("stuck_out_tongue", "😛"), ("zany_face", "🤪"), ("money_mouth_face", "🤑"), ("hugs", "🤗"),
    ("hug", "🤗"), ("thinking", "🤔"), ("shushing_face", "🤫"), ("zipper_mouth_face", "🤐"), ("raised_eyebrow", "🤨"),
    ("neutral_face", "😐"), ("expressionless", "😑"), ("no_mouth", "😶"), ("smirk", "😏"), ("unamused", "😒"),
    ("roll_eyes", "🙄"), ("grimacing", "😬"), ("relieved", "😌"), ("pensive", "😔"), ("sleepy", "😪"), ("sleeping", "😴"),
    ("mask", "😷"), ("nerd_face", "🤓"), ("sunglasses", "😎"), ("cool", "😎"), ("partying_face", "🥳"), ("confused", "😕"),
    ("worried", "😟"), ("frowning", "😦"), ("open_mouth", "😮"), ("astonished", "😲"), ("flushed", "😳"),
    ("pleading_face", "🥺"), ("pleading", "🥺"), ("cry", "😢"), ("sob", "😭"), ("scream", "😱"), ("confounded", "😖"),
    ("disappointed", "😞"), ("sweat", "😓"), ("weary", "😩"), ("tired_face", "😫"), ("yawning_face", "🥱"),
    ("triumph", "😤"), ("rage", "😡"), ("angry", "😠"), ("skull", "💀"), ("poop", "💩"), ("clown_face", "🤡"),
    ("ghost", "👻"), ("alien", "👽"), ("robot", "🤖"), ("see_no_evil", "🙈"), ("hear_no_evil", "🙉"), ("speak_no_evil", "🙊"),
    ("heart", "❤"), ("orange_heart", "🧡"), ("yellow_heart", "💛"), ("green_heart", "💚"), ("blue_heart", "💙"),
    ("purple_heart", "💜"), ("black_heart", "🖤"), ("white_heart", "🤍"), ("broken_heart", "💔"), ("two_hearts", "💕"),
    ("sparkling_heart", "💖"), ("100", "💯"), ("boom", "💥"), ("collision", "💥"), ("dizzy", "💫"), ("zzz", "💤"),
    ("wave", "👋"), ("ok_hand", "👌"), ("pinched_fingers", "🤌"), ("v", "✌"), ("crossed_fingers", "🤞"),
    ("metal", "🤘"), ("call_me_hand", "🤙"), ("point_left", "👈"), ("point_right", "👉"), ("point_up", "☝"),
    ("point_down", "👇"), ("+1", "👍"), ("thumbsup", "👍"), ("thumbs_up", "👍"), ("-1", "👎"), ("thumbsdown", "👎"),
    ("thumbs_down", "👎"), ("fist", "✊"), ("punch", "👊"), ("clap", "👏"), ("raised_hands", "🙌"), ("open_hands", "👐"),
    ("handshake", "🤝"), ("pray", "🙏"), ("muscle", "💪"), ("eyes", "👀"), ("brain", "🧠"), ("writing_hand", "✍"),
    ("nail_care", "💅"), ("selfie", "🤳"), ("shrug", "🤷"), ("facepalm", "🤦"), 
    ("dancer", "💃"), ("fire", "🔥"), ("sparkles", "✨"), ("star", "⭐"), ("star2", "🌟"),
    ("zap", "⚡"), ("sunny", "☀"), ("cloud", "☁"), ("rainbow", "🌈"), ("snowflake", "❄"), ("umbrella", "☔"),
    ("droplet", "💧"), ("ocean", "🌊"), ("rose", "🌹"), ("sunflower", "🌻"), ("seedling", "🌱"), ("four_leaf_clover", "🍀"),
    ("dog", "🐶"), ("cat", "🐱"), ("lion", "🦁"), ("unicorn", "🦄"), ("butterfly", "🦋"), ("snake", "🐍"),
    ("pizza", "🍕"), ("hamburger", "🍔"), ("fries", "🍟"), ("taco", "🌮"), ("cake", "🍰"), ("birthday", "🎂"),
    ("cookie", "🍪"), ("coffee", "☕"), ("tea", "🍵"), ("beer", "🍺"), ("beers", "🍻"), ("wine_glass", "🍷"),
    ("champagne", "🍾"), ("clinking_glasses", "🥂"), ("apple", "🍎"), ("avocado", "🥑"), ("tada", "🎉"),
    ("confetti_ball", "🎊"), ("balloon", "🎈"), ("gift", "🎁"), ("trophy", "🏆"), ("medal", "🏅"), ("soccer", "⚽"),
    ("basketball", "🏀"), ("video_game", "🎮"), ("musical_note", "🎵"), ("notes", "🎶"), ("headphones", "🎧"),
    ("art", "🎨"), ("camera", "📷"), ("movie_camera", "🎥"), ("tv", "📺"), ("phone", "📱"), ("iphone", "📱"),
    ("computer", "💻"), ("keyboard", "⌨"), ("bulb", "💡"), ("book", "📖"), ("books", "📚"), ("memo", "📝"),
    ("pencil", "✏"), ("pencil2", "✏"), ("email", "📧"), ("envelope", "✉"), ("calendar", "📅"), ("date", "📅"),
    ("pushpin", "📌"), ("paperclip", "📎"), ("lock", "🔒"), ("unlock", "🔓"), ("key", "🔑"), ("hammer", "🔨"),
    ("wrench", "🔧"), ("gear", "⚙"), ("link", "🔗"), ("mag", "🔍"), ("chart_with_upwards_trend", "📈"),
    ("chart_with_downwards_trend", "📉"), ("moneybag", "💰"), ("money_with_wings", "💸"), ("dollar", "💵"),
    ("credit_card", "💳"), ("gem", "💎"), ("bell", "🔔"), ("loudspeaker", "📢"), ("rocket", "🚀"), ("airplane", "✈"),
    ("car", "🚗"), ("taxi", "🚕"), ("bus", "🚌"), ("bike", "🚲"), ("ship", "🚢"), ("house", "🏠"), ("office", "🏢"),
    ("earth_africa", "🌍"), ("globe_with_meridians", "🌐"), ("hourglass", "⌛"), ("watch", "⌚"), ("alarm_clock", "⏰"),
    ("stopwatch", "⏱"), ("warning", "⚠"), ("no_entry", "⛔"), ("x", "❌"), ("heavy_check_mark", "✔"),
    ("white_check_mark", "✅"), ("check", "✅"), ("question", "❓"), ("exclamation", "❗"), ("bangbang", "‼"),
    ("arrow_right", "➡"), ("arrow_left", "⬅"), ("arrow_up", "⬆"), ("arrow_down", "⬇"), ("recycle", "♻"),
    ("new", "🆕"), ("free", "🆓"), ("sos", "🆘"), ("ok", "🆗"), ("cool_button", "🆒"), ("red_circle", "🔴"),
    ("green_circle", "🟢"), ("yellow_circle", "🟡"), ("blue_circle", "🔵"), 
    ("pin", "📍"), ("goat", "🐐"),
    ("salute", "🫡"), ("melting_face", "🫠"), ("heart_hands", "🫶"), ("crown", "👑"), ("ring", "💍"),
    ("kiss", "💋"), ("lips", "👄"), ("baby", "👶"), ("family", "👪"), ("thought_balloon", "💭"), ("speech_balloon", "💬"),
];

/// The emoji for a shortcode name, ignoring case.
pub fn lookup(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    TABLE.iter().find(|(n, _)| *n == name).map(|(_, e)| *e)
}

/// A finished shortcode just before the caret and what follows it:
/// "great :fire: " -> (":fire:", "🔥", " "). The shortcode must stand on its
/// own (start of the text or after a space or bracket) and be followed by a
/// space, full stop or comma.
pub fn finished_shortcode(before: &str) -> Option<(String, &'static str, String)> {
    let last = before.chars().last()?;
    if !matches!(last, ' ' | '.' | ',') {
        return None;
    }
    let head = &before[..before.len() - last.len_utf8()];
    let code = head.strip_suffix(':')?;
    let start = code.rfind(':')?;
    let name = &code[start + 1..];
    if name.is_empty() || name.len() > 32 || !name.chars().all(|c| c.is_ascii_alphanumeric() || "_+-".contains(c)) {
        return None;
    }
    if let Some(prev) = code[..start].chars().last() {
        if !prev.is_whitespace() && !"([\"'".contains(prev) {
            return None;
        }
    }
    let emoji = lookup(name)?;
    Some((format!(":{name}:"), emoji, last.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_shortcodes() {
        assert_eq!(finished_shortcode("great :fire: "), Some((":fire:".into(), "🔥", " ".into())));
        assert_eq!(finished_shortcode(":tada:."), Some((":tada:".into(), "🎉", ".".into())));
        assert_eq!(finished_shortcode("ok (:+1:,"), Some((":+1:".into(), "👍", ",".into())));
        assert_eq!(finished_shortcode("Nice :FIRE: ").map(|t| t.1), Some("🔥"));
    }

    #[test]
    fn leaves_other_colons_alone() {
        // Times, links and unknown names.
        assert_eq!(finished_shortcode("at 10:30: "), None);
        assert_eq!(finished_shortcode("https://example.com:80: "), None);
        assert_eq!(finished_shortcode("note:fire: "), None);
        assert_eq!(finished_shortcode(":notanemoji: "), None);
        assert_eq!(finished_shortcode(":fire:"), None);
        assert_eq!(finished_shortcode("Dear Sir: "), None);
    }

    #[test]
    fn every_emoji_is_one_character() {
        for (name, e) in TABLE {
            assert_eq!(e.chars().count(), 1, "{name}");
        }
    }
}
