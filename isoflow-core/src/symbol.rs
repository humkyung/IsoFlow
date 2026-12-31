//! Resolve high-risk SKEY collisions before choosing a drawing primitive.
//! Unknown codes are delegated to the rendering catalogue, never guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Symbol {
    Gate,
    Globe,
    Tee,
    TeedEccentricReducer,
    EccentricReducer,
    Bellows,
    Trap,
    Unresolved,
    Catalogue,
}
pub fn resolve(kind: &str, key: &str) -> Symbol {
    use Symbol::*;
    let kind = kind.trim().to_ascii_uppercase();
    let key = key.trim().to_ascii_uppercase();
    match (kind.as_str(), key.as_str()) {
        ("REDUCER-ECCENTRIC-TEED", "EXBW" | "EXFL") => TeedEccentricReducer,
        ("REDUCER-ECCENTRIC", "EXBW" | "EXFL") => EccentricReducer,
        ("MISC-COMPONENT" | "EXPANSION-JOINT", "EXBW" | "EXFL") => Bellows,
        ("TEE", "TROF" | "TOSO") => Tee,
        ("TRAP" | "TRAP-RETURN" | "TRAP-OFFSET", "TROF" | "TOSO") => Trap,
        ("VALVE", "VTFL") => Gate,
        ("VALVE", "VGFL") => Globe,
        (_, "EXBW" | "EXFL" | "TROF" | "TOSO") => Unresolved,
        _ => Catalogue,
    }
}
#[cfg(test)]
mod tests {
    use super::{resolve, Symbol::*};
    #[test]
    fn same_key_different_components() {
        for k in ["EXFL", "EXBW"] {
            assert_eq!(resolve("REDUCER-ECCENTRIC-TEED", k), TeedEccentricReducer);
            assert_eq!(resolve("MISC-COMPONENT", k), Bellows);
            assert_eq!(resolve("", k), Unresolved);
        }
        for k in ["TROF", "TOSO"] {
            assert_eq!(resolve("TEE", k), Tee);
            assert_eq!(resolve("TRAP", k), Trap);
            assert_eq!(resolve("PIPE", k), Unresolved);
        }
    }
    #[test]
    fn valve_keys() {
        assert_eq!(resolve("valve", " vtfl "), Gate);
        assert_eq!(resolve("VALVE", "VGFL"), Globe);
        assert_eq!(resolve("PIPE", ""), Catalogue);
    }
}
