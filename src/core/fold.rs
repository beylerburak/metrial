//! Case- and accent-insensitive text for search ("ayse" finds "Ayşe Yılmaz").
//!
//! One table folds Turkish letters (ı İ ş ğ ü ö ç) and common Latin accents to ASCII. Rust
//! folds the search term with [`fold`]; SQL folds the column with
//! `lower(translate(col, FROM, TO))` using [`FROM`] and [`TO`] as parameters, so both sides
//! use the same table. The web UI has the same table in `web/src/lib/fold.ts`.

/// Characters to replace and what they become (same length, char by char).
pub const FROM: &str = "İIıŞşĞğÜüÖöÇçÂâÎîÛûÀÁÄÃÅàáäãåÈÉÊËèéêëÌÍÏìíïÒÓÔÕòóôõÙÚùúÑñÝýÿ";
pub const TO: &str = "iiissgguuooccaaiiuuaaaaaaaaaaeeeeeeeeiiiiiioooooooouuuunnyyy";

/// Lowercase with the table above applied.
pub fn fold(text: &str) -> String {
    let from: Vec<char> = FROM.chars().collect();
    let to: Vec<char> = TO.chars().collect();
    text.chars()
        .flat_map(|c| match from.iter().position(|f| *f == c) {
            Some(i) => vec![to[i]],
            None => c.to_lowercase().collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_aligned() {
        assert_eq!(FROM.chars().count(), TO.chars().count());
    }

    #[test]
    fn turkish_letters_fold_to_ascii() {
        assert_eq!(fold("Ayşe Yılmaz"), "ayse yilmaz");
        assert_eq!(fold("İSTANBUL ığdır"), "istanbul igdir");
        assert_eq!(fold("ŞĞÜÖÇ şğüöç"), "sguoc sguoc");
        assert_eq!(fold("ISPARTA"), "isparta");
        assert_eq!(fold("Ayse"), fold("AYŞE"));
    }

    #[test]
    fn latin_accents_fold_and_plain_text_only_lowercases() {
        assert_eq!(fold("Crème Brûlée Ñandú"), "creme brulee nandu");
        assert_eq!(fold("Example.COM"), "example.com");
        assert_eq!(fold("Ж"), "ж");
    }
}
