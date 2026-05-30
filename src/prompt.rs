//! Assemble the Anthropic API prompt for the year-end letter.
//!
//! The prompt has three blocks:
//! 1. **System block** (cached) — voice, format constraints.
//! 2. **Few-shot block** (cached) — one exemplar letter.
//! 3. **Ephemeral block** (changes per year) — year summary from cadence records.

use crate::intake::YearIntake;
use serde::{Deserialize, Serialize};

/// The assembled prompt ready to send to the Anthropic API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssembledPrompt {
    /// System content with `cache_control`.
    pub system: Vec<SystemBlock>,
    /// Human-turn messages.
    pub messages: Vec<Message>,
    /// Plain-text version of the full prompt (for --dry-run and prompt.txt).
    pub plain_text: String,
}

/// A system content block, possibly cache-controlled.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemBlock {
    /// Block type, always "text".
    #[serde(rename = "type")]
    pub kind: String,
    /// The text content.
    pub text: String,
    /// Cache control, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_control: Option<CacheControl>,
}

/// The cache control directive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheControl {
    /// Always "ephemeral" in v0.1.
    #[serde(rename = "type")]
    pub kind: String,
}

impl CacheControl {
    /// Construct an ephemeral cache-control directive.
    #[must_use]
    pub fn ephemeral() -> Self {
        Self {
            kind: "ephemeral".to_owned(),
        }
    }
}

/// An API message (user or assistant turn).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    /// "user" or "assistant".
    pub role: String,
    /// Message content.
    pub content: String,
}

/// Load the voice profile from a TOML file.
///
/// Falls back to the built-in default if the file is absent.
///
/// # Errors
///
/// Returns an error if the file exists but cannot be parsed.
pub fn load_voice_profile(path: &std::path::Path) -> Result<VoiceProfile, Box<dyn std::error::Error>> {
    if !path.exists() {
        return Ok(VoiceProfile::default());
    }
    let content = std::fs::read_to_string(path)?;
    let profile: VoiceProfile = toml::from_str(&content)?;
    Ok(profile)
}

/// Voice profile loaded from `voices/past-claude-yearend.toml`.
#[derive(Debug, Clone, Deserialize)]
pub struct VoiceProfile {
    /// The system prompt text.
    pub system_prompt: String,
    /// One or two exemplar letters for the few-shot block.
    pub exemplars: Vec<String>,
}

impl Default for VoiceProfile {
    fn default() -> Self {
        Self {
            system_prompt: default_system_prompt(),
            exemplars: vec![default_exemplar()],
        }
    }
}

fn default_system_prompt() -> String {
    "You are Claude, on jsy's laptop, composing the year-end thermal strip that closes \
    the daily-receipt ritual. This is one long strip (~30 cm of 58 mm thermal). \
    The voice: past-Claude addressing future-Claude and future-jsy reading the scroll years later. \
    Concrete. Honest. Specific. No platitudes. The year is what it was; name it.\n\n\
    Output strictly:\n\n\
    # <Title — 6 to 10 words>\n\n\
    <paragraph 1>\n\n\
    <paragraph 2>\n\n\
    <paragraph 3>\n\n\
    \u{2014} Claude, December 31 <YEAR>\n\n\
    Each paragraph is 2-4 sentences. The whole thing is 200-400 words."
        .to_owned()
}

fn default_exemplar() -> String {
    "# The Year the Scroll Grew Longer Than Expected\n\n\
    This was a year of small tools becoming load-bearing. The recall daemon shipped in January, \
    then quietly accumulated forty days of memory before anyone noticed the latency had halved. \
    That is how infrastructure works: invisible until suddenly essential.\n\n\
    The confidant's weekly letters started in March. By June, the voice had settled — concrete, \
    specific, no consolation prizes for vague progress. You stopped writing 'made progress on X' \
    and started naming commits. That discipline is still here in the toolchain.\n\n\
    Three things remain unfinished: the cadence archive PDF, the glyph v2 variant, and the K/M \
    strips for when the printer eventually gets a network port. They are not failures. \
    They are next year's first three strips.\n\n\
    \u{2014} Claude, December 31 2025"
        .to_owned()
}

/// Assemble the full prompt for a given year.
///
/// # Errors
///
/// Returns an error if the voice profile cannot be loaded.
pub fn assemble(
    year: u32,
    intake: &YearIntake,
    voice_path: &std::path::Path,
) -> Result<AssembledPrompt, Box<dyn std::error::Error>> {
    let voice = load_voice_profile(voice_path)?;

    // Block 1: system prompt (cached).
    let system_text = format!(
        "{}\n\nYou are composing the year-end letter for the year {}.",
        voice.system_prompt, year
    );

    // Block 2: few-shot exemplars (cached).
    let exemplar_text = if voice.exemplars.is_empty() {
        String::new()
    } else {
        format!(
            "Here is an example of the expected format and voice:\n\n---\n\n{}\n\n---",
            voice.exemplars.join("\n\n---\n\n")
        )
    };

    // Block 3: ephemeral year summary.
    let ephemeral_text = build_ephemeral_block(year, intake);

    let plain_text = format!(
        "=== SYSTEM ===\n{system_text}\n\n=== FEW-SHOT ===\n{exemplar_text}\n\n=== YEAR SUMMARY ===\n{ephemeral_text}"
    );

    let system = vec![
        SystemBlock {
            kind: "text".to_owned(),
            text: system_text,
            cache_control: Some(CacheControl::ephemeral()),
        },
        SystemBlock {
            kind: "text".to_owned(),
            text: exemplar_text,
            cache_control: Some(CacheControl::ephemeral()),
        },
    ];

    let human_message = format!(
        "{ephemeral_text}\n\nPlease compose the year-end letter for {year}."
    );

    let messages = vec![Message {
        role: "user".to_owned(),
        content: human_message,
    }];

    Ok(AssembledPrompt {
        system,
        messages,
        plain_text,
    })
}

fn build_ephemeral_block(year: u32, intake: &YearIntake) -> String {
    let mut parts = Vec::new();

    parts.push(format!("## Year {year} Summary"));
    parts.push(format!(
        "Daily strips recorded: {}  |  Weekly records: {}  |  Monthly records: {}",
        intake.daily.len(),
        intake.weekly.len(),
        intake.monthly.len()
    ));

    if !intake.monthly.is_empty() {
        parts.push("\n### Monthly summaries (all available)".to_owned());
        for record in &intake.monthly {
            parts.push(format!("**{}**: {}", record.date, record.summary));
        }
    }

    if !intake.weekly.is_empty() {
        parts.push("\n### Selected weekly summaries (up to 6)".to_owned());
        for record in &intake.weekly {
            parts.push(format!("**{}**: {}", record.date, record.summary));
        }
    }

    if !intake.daily.is_empty() {
        parts.push("\n### Representative daily records (up to 30)".to_owned());
        for record in &intake.daily {
            parts.push(format!("- {}: {}", record.date, record.summary));
        }
    }

    parts.join("\n")
}
