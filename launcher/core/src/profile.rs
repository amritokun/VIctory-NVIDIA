//! Profiles (`victory.launcher.profile.v1`) and the effective environment.
//! Every variable keeps its origin: nothing applied is hidden.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const PROFILE_SCHEMA: &str = "victory.launcher.profile.v1";

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Profile {
    pub schema: String,
    pub name: String,
    pub victory_exe: String,
    pub game_exe: String,
    pub game_dir: String,
    pub console: String,
    #[serde(default)]
    pub args_extra: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    pub diagnostics_level: String,
    pub cache: CacheChoice,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct CacheChoice {
    /// `USE_EXISTING` or `NEW_CLEAN_CACHE`. `WARM` is planned and displayed only.
    pub mode: String,
    pub dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Launcher,
    Profile,
}

impl Origin {
    pub fn label(&self) -> &'static str {
        match self {
            Origin::Launcher => "launcher",
            Origin::Profile => "profile",
        }
    }
}

/// One effective variable and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveVar {
    pub name: String,
    pub value: String,
    pub origin: Origin,
}

/// Errors are explicit: the profile is rejected, never silently fixed.
#[derive(Debug, PartialEq, Eq)]
pub enum ProfileError {
    Json(String),
    Schema(String),
    Field(&'static str, String),
    NonVictoryVariable(String),
}

impl std::fmt::Display for ProfileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProfileError::Json(e) => write!(f, "profile is not valid JSON: {e}"),
            ProfileError::Schema(s) => write!(f, "unsupported profile schema {s:?}"),
            ProfileError::Field(name, why) => write!(f, "field {name}: {why}"),
            ProfileError::NonVictoryVariable(k) => {
                write!(f, "env entry {k:?} is not a VICTORY_* variable")
            }
        }
    }
}

impl Profile {
    pub fn parse(text: &str) -> Result<Profile, ProfileError> {
        let p: Profile =
            serde_json::from_str(text).map_err(|e| ProfileError::Json(e.to_string()))?;
        p.validate()?;
        Ok(p)
    }

    pub fn validate(&self) -> Result<(), ProfileError> {
        if self.schema != PROFILE_SCHEMA {
            return Err(ProfileError::Schema(self.schema.clone()));
        }
        if self.name.trim().is_empty() {
            return Err(ProfileError::Field("name", "empty".into()));
        }
        for (field, v) in [
            ("victory_exe", &self.victory_exe),
            ("game_exe", &self.game_exe),
            ("game_dir", &self.game_dir),
        ] {
            if v.trim().is_empty() {
                return Err(ProfileError::Field(field, "empty".into()));
            }
        }
        if !matches!(self.console.as_str(), "series-x" | "series-s") {
            return Err(ProfileError::Field(
                "console",
                format!("{:?} is not series-x or series-s", self.console),
            ));
        }
        if !matches!(
            self.diagnostics_level.as_str(),
            "DISABLED" | "BASIC" | "DETAILED"
        ) {
            return Err(ProfileError::Field(
                "diagnostics_level",
                format!("{:?} is unknown", self.diagnostics_level),
            ));
        }
        if !matches!(
            self.cache.mode.as_str(),
            "USE_EXISTING" | "NEW_CLEAN_CACHE" | "WARM"
        ) {
            return Err(ProfileError::Field(
                "cache.mode",
                format!("{:?} is unknown", self.cache.mode),
            ));
        }
        for k in self.env.keys() {
            if !k.starts_with("VICTORY_") {
                return Err(ProfileError::NonVictoryVariable(k.clone()));
            }
        }
        Ok(())
    }
}

/// The effective environment: launcher defaults first, then the profile's own
/// variables on top (each one tagged with where it came from). Sorted by name.
pub fn effective_env(
    launcher_defaults: &[(String, String)],
    profile: &Profile,
) -> Vec<EffectiveVar> {
    let mut map: BTreeMap<String, EffectiveVar> = BTreeMap::new();
    for (k, v) in launcher_defaults {
        map.insert(
            k.clone(),
            EffectiveVar {
                name: k.clone(),
                value: v.clone(),
                origin: Origin::Launcher,
            },
        );
    }
    for (k, v) in &profile.env {
        map.insert(
            k.clone(),
            EffectiveVar {
                name: k.clone(),
                value: v.clone(),
                origin: Origin::Profile,
            },
        );
    }
    map.into_values().collect()
}

/// Human-readable preview of the exact command and environment. Nothing runs.
pub fn command_preview(profile: &Profile, env: &[EffectiveVar]) -> String {
    let mut s = String::new();
    for v in env {
        s.push_str(&format!(
            "set {}={}   # {}\n",
            v.name,
            v.value,
            v.origin.label()
        ));
    }
    let mut args = vec![
        format!("\"{}\"", profile.victory_exe),
        "run".to_string(),
        format!("\"{}\"", profile.game_exe),
        "--console".to_string(),
        profile.console.clone(),
        "--execute".to_string(),
    ];
    args.extend(profile.args_extra.iter().cloned());
    s.push_str(&format!(
        "cd /d \"{}\"\n{}\n",
        profile.game_dir,
        args.join(" ")
    ));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{
      "schema": "victory.launcher.profile.v1",
      "name": "FIDELITY",
      "victory_exe": "C:\\b\\victory.exe",
      "game_exe": "C:\\g\\game_scarlett_master.exe",
      "game_dir": "C:\\g",
      "console": "series-x",
      "env": { "VICTORY_LEAVE_OUT": "", "VICTORY_PIPELINE_BOOK": "1" },
      "diagnostics_level": "BASIC",
      "cache": { "mode": "USE_EXISTING", "dir": "C:\\c" }
    }"#;

    #[test]
    fn valid_profile_parses() {
        let p = Profile::parse(GOOD).unwrap();
        assert_eq!(p.name, "FIDELITY");
    }

    #[test]
    fn rejects_wrong_schema_console_level_and_non_victory_env() {
        assert!(matches!(
            Profile::parse(&GOOD.replace("profile.v1", "profile.v9")),
            Err(ProfileError::Schema(_))
        ));
        assert!(matches!(
            Profile::parse(&GOOD.replace("series-x", "xbox")),
            Err(ProfileError::Field("console", _))
        ));
        assert!(matches!(
            Profile::parse(&GOOD.replace("BASIC", "TRACE")),
            Err(ProfileError::Field("diagnostics_level", _))
        ));
        assert!(matches!(
            Profile::parse(&GOOD.replace("VICTORY_PIPELINE_BOOK", "PATH")),
            Err(ProfileError::NonVictoryVariable(_))
        ));
        assert!(matches!(
            Profile::parse("{not json"),
            Err(ProfileError::Json(_))
        ));
    }

    #[test]
    fn effective_env_keeps_origin_and_profile_wins() {
        let p = Profile::parse(GOOD).unwrap();
        let defaults = vec![
            ("VICTORY_LEAVE_OUT".to_string(), "02384a".to_string()),
            ("VICTORY_SOFT_VIEWS".to_string(), "copies".to_string()),
        ];
        let env = effective_env(&defaults, &p);
        let leave = env.iter().find(|v| v.name == "VICTORY_LEAVE_OUT").unwrap();
        assert_eq!(leave.value, "");
        assert_eq!(leave.origin, Origin::Profile);
        let soft = env.iter().find(|v| v.name == "VICTORY_SOFT_VIEWS").unwrap();
        assert_eq!(soft.origin, Origin::Launcher);
    }

    #[test]
    fn env_order_does_not_depend_on_input_order() {
        let p = Profile::parse(GOOD).unwrap();
        let a = vec![
            ("VICTORY_A".to_string(), "1".to_string()),
            ("VICTORY_B".to_string(), "2".to_string()),
        ];
        let b = vec![
            ("VICTORY_B".to_string(), "2".to_string()),
            ("VICTORY_A".to_string(), "1".to_string()),
        ];
        assert_eq!(effective_env(&a, &p), effective_env(&b, &p));
    }

    #[test]
    fn preview_shows_every_variable_and_the_command() {
        let p = Profile::parse(GOOD).unwrap();
        let env = effective_env(&[], &p);
        let text = command_preview(&p, &env);
        assert!(text.contains("set VICTORY_PIPELINE_BOOK=1"));
        assert!(text.contains("--console series-x --execute"));
    }
}
