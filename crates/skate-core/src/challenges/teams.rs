//! Team row names (contest_shared setup_code @341-431; doc 42 "Team contests"). Every name but the player's team name
//! is a text id whose localized text retail cuts with `string.sub(text, 2)` (its first character dropped).

/// One team's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TeamName {
    /// A text id, shown localized without its first character.
    Text(String),
    /// The player's career team name (Progression.GetTeamName), as is.
    PlayerTeam,
    /// Text shown as is (the graph's missing-data text).
    Literal(String),
}

/// The names of team 0 (the player's) and team 1. A mod can replace the text ids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameTexts {
    pub goofy: String,
    pub regular: String,
    pub missing: String,
}

impl Default for NameTexts {
    fn default() -> Self {
        Self { goofy: "ID_GVR_TEAM_GOOFY".into(), regular: "ID_GVR_TEAM_REGULAR".into(), missing: "#Missing TeamNames. Fix Data".into() }
    }
}

/// IsGVR: the player's team takes the player's stance name (AI.GetIfSkaterIsRegularStance), the other team the
/// other one. Otherwise the player's team name, and for the other team `pool[pick % len]` (Random.GetRandomNumber over
/// TeamNames), or the missing text when the pool is empty.
pub fn names(gvr: bool, player_regular: bool, pool: &[String], pick: usize, texts: &NameTexts) -> [TeamName; 2] {
    if gvr {
        let (mine, other) = if player_regular { (&texts.regular, &texts.goofy) } else { (&texts.goofy, &texts.regular) };
        return [TeamName::Text(mine.clone()), TeamName::Text(other.clone())];
    }
    let other = if pool.is_empty() { TeamName::Literal(texts.missing.clone()) } else { TeamName::Text(pool[pick % pool.len()].clone()) };
    [TeamName::PlayerTeam, other]
}

/// `string.sub(text, 2)`: the localized text without its first character.
pub fn cut(text: &str) -> &str {
    text.char_indices().nth(1).map_or("", |(i, _)| &text[i..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn team_names_follow_the_graph() {
        let t = NameTexts::default();
        let gvr = names(true, true, &[], 0, &t);
        assert_eq!(gvr, [TeamName::Text("ID_GVR_TEAM_REGULAR".into()), TeamName::Text("ID_GVR_TEAM_GOOFY".into())]);
        assert_eq!(names(true, false, &[], 0, &t)[0], TeamName::Text("ID_GVR_TEAM_GOOFY".into()));
        let pool = vec!["ID_TEAMNAME_CLICHE".to_string(), "ID_TEAMNAME_HESH".into()];
        assert_eq!(names(false, true, &pool, 3, &t), [TeamName::PlayerTeam, TeamName::Text("ID_TEAMNAME_HESH".into())]);
        assert_eq!(names(false, false, &[], 0, &t)[1], TeamName::Literal("#Missing TeamNames. Fix Data".into()));
        assert_eq!((cut("_Cliche"), cut("a"), cut("")), ("Cliche", "", ""));
    }
}
