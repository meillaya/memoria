//! Every user-facing string. The banned-words test keeps marketing language
//! out of the product.

pub const APP_NAME: &str = "Memoria";

// Tray / menu
pub const TRAY_START: &str = "Start dictation";
pub const TRAY_STOP: &str = "Stop dictation";
pub const TRAY_CANCEL: &str = "Cancel";
pub const TRAY_SETTINGS: &str = "Settings…";
pub const TRAY_HISTORY: &str = "History";
pub const TRAY_COPY_LAST: &str = "Copy last transcript";
pub const TRAY_QUIT: &str = "Quit Memoria";

// HUD
pub const HUD_LISTENING: &str = "Listening";
pub const HUD_TRANSCRIBING: &str = "Transcribing";
pub const HUD_INSERTED: &str = "Inserted";
pub const HUD_COPIED: &str = "Copied to clipboard";
pub const HUD_NO_SPEECH: &str = "No speech";
pub const HUD_NO_MIC: &str = "No microphone";
pub const HUD_FOCUS_CHANGED: &str = "Copied — window changed";
pub const HUD_MODEL_MISSING: &str = "Model not loaded";

// Page titles
pub const PAGE_GENERAL: &str = "General";
pub const PAGE_AUDIO: &str = "Audio";
pub const PAGE_MODELS: &str = "Models";
pub const PAGE_INSERTION: &str = "Insertion";
pub const PAGE_DICTIONARY: &str = "Dictionary";
pub const PAGE_SNIPPETS: &str = "Snippets";
pub const PAGE_COMMANDS: &str = "Commands";
pub const PAGE_HISTORY: &str = "History";
pub const PAGE_ABOUT: &str = "About";

// General
pub const LABEL_LANGUAGE: &str = "Language";
pub const LABEL_MODE: &str = "Mode";
pub const MODE_TOGGLE: &str = "Toggle";
pub const MODE_PTT: &str = "Push to talk";
pub const LABEL_TRAILING_SPACE: &str = "Trailing space";
pub const LABEL_LAUNCH_AT_LOGIN: &str = "Launch at login";
pub const LABEL_FILLERS: &str = "Remove filler words";
pub const LABEL_COMMANDS: &str = "Spoken commands";
pub const HINT_COMMANDS: &str = "new paragraph, new line, scratch that, all caps";
pub const LABEL_DRY_RUN: &str = "Don't insert text";
pub const LABEL_LLM_CLEANUP: &str = "Local LLM cleanup";
pub const HINT_LLM: &str =
    "Uses a local OpenAI-compatible model server; rule cleanup is used if it fails.";

// Audio
pub const LABEL_INPUT: &str = "Input";
pub const LABEL_AUDIO_LEVEL: &str = "Level";
pub const LABEL_STOP_SILENCE: &str = "Stop after silence";
pub const LABEL_MAX_LENGTH: &str = "Max length";
pub const AUDIO_DEFAULT: &str = "System default";
pub const AUDIO_NO_DEVICES: &str = "No input devices.";
pub const AUDIO_DEFAULT_TAG: &str = "Default";

// Models
pub const LABEL_MODEL: &str = "Model";
pub const LABEL_LANGUAGES: &str = "Languages";
pub const LABEL_SIZE: &str = "Size";
pub const LABEL_STATUS: &str = "Status";
pub const MODEL_ACTIVE: &str = "Active";
pub const MODEL_INSTALLED: &str = "Installed";
pub const MODEL_NOT_INSTALLED: &str = "Not installed";
pub const ACTION_DOWNLOAD: &str = "Download";
pub const ACTION_REMOVE: &str = "Remove";
pub const ACTION_SET_ACTIVE: &str = "Set active";
pub const HINT_MODELS: &str =
    "Models are verified with SHA-256. Downloads only happen when you press Download.";

// Insertion
pub const LABEL_METHOD: &str = "Method";
pub const METHOD_AUTO: &str = "Automatic";
pub const METHOD_TYPE: &str = "Type";
pub const METHOD_PASTE: &str = "Paste";
pub const LABEL_RESTORE_CLIPBOARD: &str = "Restore clipboard after paste";
pub const LABEL_FOCUS_GUARD: &str = "Don't insert if the window changed";
pub const LABEL_UNKNOWN_FOCUS: &str = "Unknown window";
pub const LABEL_NEWLINES: &str = "Newlines";
pub const NEWLINES_PRESERVE: &str = "Preserve";
pub const NEWLINES_SPACE: &str = "Replace with spaces";
pub const LABEL_NON_ASCII: &str = "Non-ASCII text";
pub const LABEL_PER_APP: &str = "Per-app overrides";

// Dictionary / snippets / commands
pub const HINT_DICTIONARY: &str = "Words the model should write your way.";
pub const EMPTY_DICTIONARY: &str = "No words.";
pub const LABEL_HEARD: &str = "Heard";
pub const LABEL_REPLACE_WITH: &str = "Replace with";
pub const HINT_SNIPPETS: &str = "Say a phrase to insert text or a block.";
pub const EMPTY_SNIPPETS: &str = "No snippets.";
pub const LABEL_SAY: &str = "Say";
pub const LABEL_INSERT: &str = "Insert";
pub const ACTION_ADD: &str = "Add";
pub const LABEL_COMMANDS_TOGGLE: &str = "Enable spoken commands";
pub const COMMAND_NEW_PARAGRAPH: &str = "new paragraph";
pub const COMMAND_NEW_LINE: &str = "new line";
pub const COMMAND_SCRATCH_THAT: &str = "scratch that";
pub const COMMAND_ALL_CAPS: &str = "all caps";
pub const COMMAND_NEW_PARAGRAPH_HINT: &str = "Start a new paragraph";
pub const COMMAND_NEW_LINE_HINT: &str = "Start a new line";
pub const COMMAND_SCRATCH_THAT_HINT: &str = "Discard the current transcript";
pub const COMMAND_ALL_CAPS_HINT: &str = "Uppercase the transcript";

// History
pub const SEARCH_PLACEHOLDER: &str = "Search";
pub const HISTORY_EMPTY: &str = "No history.";
pub const LABEL_TIME: &str = "Time";
pub const LABEL_TEXT: &str = "Text";
pub const LABEL_APP: &str = "App";
pub const ACTION_COPY: &str = "Copy";
pub const ACTION_INSERT: &str = "Insert";
pub const ACTION_DELETE: &str = "Delete";
pub const ACTION_CLEAR_HISTORY: &str = "Clear history";
pub const LABEL_KEEP_HISTORY: &str = "Keep history for";
pub const ACTION_REFRESH: &str = "Refresh";

// About
pub const LABEL_VERSION: &str = "Version";
pub const LABEL_ENGINE: &str = "Engine";
pub const LABEL_COMPUTE: &str = "Compute";
pub const LABEL_PERMISSIONS: &str = "Permissions";
pub const LABEL_LAST_LATENCY: &str = "Last latency";
pub const LABEL_CONFIG_PATH: &str = "Config path";
pub const LABEL_HISTORY_PATH: &str = "History path";
pub const LABEL_MODEL_PATH: &str = "Model path";
pub const ACTION_COPY_DIAGNOSTICS: &str = "Copy diagnostics";
pub const ACTION_QUIT: &str = "Quit Memoria";
pub const ONBOARD_TITLE: &str = "Set up dictation";
pub const ONBOARD_MIC: &str = "Microphone";
pub const ONBOARD_MIC_HINT: &str = "Choose the input you speak into.";
pub const ONBOARD_HOTKEY: &str = "Hotkey";
pub const ONBOARD_HOTKEY_HINT: &str = "Add this line to your niri config.";
pub const ONBOARD_HOTKEY_CODE: &str = "Mod+Alt+D repeat=false { spawn-sh \"memoria toggle\"; }";
pub const ONBOARD_MODEL: &str = "Model";
pub const ONBOARD_MODEL_HINT: &str = "One model is enough. You can change this later.";
pub const ONBOARD_DONE: &str = "Start dictating";
pub const HINT_MODE_LINUX: &str =
    "On Linux, start and stop with a niri binding. Push to talk is available on macOS.";
pub const ONBOARD_PERMISSIONS: &str = "Permissions";
pub const ONBOARD_PERMISSION_HINT: &str = "macOS asks for these on first use.";
pub const ONBOARD_MIC_PERMISSION: &str = "Microphone";
pub const ONBOARD_AX_PERMISSION: &str = "Accessibility";
pub const ONBOARD_ALLOWED: &str = "Allowed";
pub const ONBOARD_NOT_ALLOWED: &str = "Not allowed";
pub const ACTION_OPEN_SETTINGS: &str = "Open System Settings";
pub const HINT_HOTKEY_MAC: &str = "Hotkeys are set in config.toml under [hotkey].";
pub const STATUS_IDLE: &str = "Idle";
pub const STATUS_RECORDING: &str = "Recording";

pub const ALL: &[&str] = &[
    APP_NAME,
    TRAY_START,
    TRAY_STOP,
    TRAY_CANCEL,
    TRAY_SETTINGS,
    TRAY_HISTORY,
    TRAY_COPY_LAST,
    TRAY_QUIT,
    HUD_LISTENING,
    HUD_TRANSCRIBING,
    HUD_INSERTED,
    HUD_COPIED,
    HUD_NO_SPEECH,
    HUD_NO_MIC,
    HUD_FOCUS_CHANGED,
    HUD_MODEL_MISSING,
    PAGE_GENERAL,
    PAGE_AUDIO,
    PAGE_MODELS,
    PAGE_INSERTION,
    PAGE_DICTIONARY,
    PAGE_SNIPPETS,
    PAGE_COMMANDS,
    PAGE_HISTORY,
    PAGE_ABOUT,
    LABEL_LANGUAGE,
    LABEL_MODE,
    MODE_TOGGLE,
    MODE_PTT,
    LABEL_TRAILING_SPACE,
    LABEL_LAUNCH_AT_LOGIN,
    LABEL_FILLERS,
    LABEL_COMMANDS,
    HINT_COMMANDS,
    LABEL_DRY_RUN,
    LABEL_LLM_CLEANUP,
    HINT_LLM,
    LABEL_INPUT,
    LABEL_AUDIO_LEVEL,
    LABEL_STOP_SILENCE,
    LABEL_MAX_LENGTH,
    AUDIO_DEFAULT,
    AUDIO_NO_DEVICES,
    AUDIO_DEFAULT_TAG,
    LABEL_MODEL,
    LABEL_LANGUAGES,
    LABEL_SIZE,
    LABEL_STATUS,
    MODEL_ACTIVE,
    MODEL_INSTALLED,
    MODEL_NOT_INSTALLED,
    ACTION_DOWNLOAD,
    ACTION_REMOVE,
    ACTION_SET_ACTIVE,
    HINT_MODELS,
    LABEL_METHOD,
    METHOD_AUTO,
    METHOD_TYPE,
    METHOD_PASTE,
    LABEL_RESTORE_CLIPBOARD,
    LABEL_FOCUS_GUARD,
    LABEL_UNKNOWN_FOCUS,
    LABEL_NEWLINES,
    NEWLINES_PRESERVE,
    NEWLINES_SPACE,
    LABEL_NON_ASCII,
    LABEL_PER_APP,
    HINT_DICTIONARY,
    EMPTY_DICTIONARY,
    LABEL_HEARD,
    LABEL_REPLACE_WITH,
    HINT_SNIPPETS,
    EMPTY_SNIPPETS,
    LABEL_SAY,
    LABEL_INSERT,
    ACTION_ADD,
    LABEL_COMMANDS_TOGGLE,
    COMMAND_NEW_PARAGRAPH,
    COMMAND_NEW_LINE,
    COMMAND_SCRATCH_THAT,
    COMMAND_ALL_CAPS,
    COMMAND_NEW_PARAGRAPH_HINT,
    COMMAND_NEW_LINE_HINT,
    COMMAND_SCRATCH_THAT_HINT,
    COMMAND_ALL_CAPS_HINT,
    SEARCH_PLACEHOLDER,
    HISTORY_EMPTY,
    LABEL_TIME,
    LABEL_TEXT,
    LABEL_APP,
    ACTION_COPY,
    ACTION_INSERT,
    ACTION_DELETE,
    ACTION_CLEAR_HISTORY,
    LABEL_KEEP_HISTORY,
    ACTION_REFRESH,
    LABEL_VERSION,
    LABEL_ENGINE,
    LABEL_COMPUTE,
    LABEL_PERMISSIONS,
    LABEL_LAST_LATENCY,
    LABEL_CONFIG_PATH,
    LABEL_HISTORY_PATH,
    LABEL_MODEL_PATH,
    ACTION_COPY_DIAGNOSTICS,
    ACTION_QUIT,
    STATUS_IDLE,
    STATUS_RECORDING,
    ONBOARD_TITLE,
    ONBOARD_MIC,
    ONBOARD_MIC_HINT,
    ONBOARD_HOTKEY,
    ONBOARD_HOTKEY_HINT,
    ONBOARD_HOTKEY_CODE,
    ONBOARD_MODEL,
    ONBOARD_MODEL_HINT,
    ONBOARD_DONE,
    HINT_MODE_LINUX,
    ONBOARD_PERMISSIONS,
    ONBOARD_PERMISSION_HINT,
    ONBOARD_MIC_PERMISSION,
    ONBOARD_AX_PERMISSION,
    ONBOARD_ALLOWED,
    ONBOARD_NOT_ALLOWED,
    ACTION_OPEN_SETTINGS,
    HINT_HOTKEY_MAC,
];

#[cfg(test)]
mod tests {
    use super::*;

    const BANNED: &[&str] = &[
        "ai",
        "powered",
        "magic",
        "smart",
        "seamless",
        "effortless",
        "supercharge",
        "unlock",
        "revolutionary",
        "blazing",
        "lightning",
        "empower",
        "just",
        "simply",
        "copilot",
    ];

    #[test]
    fn no_marketing_language_or_ai_isms() {
        for s in ALL {
            let lower = s.to_lowercase();
            for b in BANNED {
                // whole-word check so "maintain" or "detail" are not false positives
                let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
                assert!(!words.contains(b), "banned word {b:?} in {s:?}");
            }
            assert!(!s.contains('!'), "exclamation mark in {s:?}");
            assert!(
                !s.chars()
                    .any(|c| c as u32 >= 0x1F300 && c as u32 <= 0x1FAFF),
                "emoji in {s:?}"
            );
        }
    }

    #[test]
    fn labels_are_short() {
        // Hint sentences may be longer; labels and actions stay compact.
        for s in ALL {
            assert!(s.chars().count() <= 96, "too long: {s:?}");
        }
    }
}
