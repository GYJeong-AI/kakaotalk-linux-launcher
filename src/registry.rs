//! Read just the named values from one Wine registry file, once.
//! No Wine bootstrap or persistent copies of the registry.
use crate::store;
use anyhow::{Result, ensure};
use std::{
    io::{BufRead, BufReader, Read},
    path::Path,
};

/// A request contains a literal subkey and value name, without a hive.
/// None means absent. Only selected values ever leave this module.
pub(crate) fn selected(
    path: &Path,
    limit: u64,
    names: &[(&str, &str)],
) -> Result<Vec<Option<Vec<u8>>>> {
    let file = store::input(path, limit)?;
    let mut reader = BufReader::with_capacity(64 * 1024, file.take(limit + 1));
    let values = collect(&mut reader, names)?;
    ensure!(
        reader.get_ref().limit() > 0,
        "레지스트리 크기가 변경됐습니다"
    );
    Ok(values)
}

fn collect(reader: &mut impl BufRead, names: &[(&str, &str)]) -> Result<Vec<Option<Vec<u8>>>> {
    let requested: Vec<_> = names
        .iter()
        .map(|(key, name)| {
            let key = format!("[{}]", key.replace('\\', "\\\\"));
            let value = if *name == "@" {
                "@".into()
            } else {
                format!("\"{name}\"")
            };
            (key.into_bytes(), value.into_bytes())
        })
        .collect();
    let mut active: Vec<usize> = Vec::new();
    let mut results = vec![None; names.len()];
    let mut line = Vec::with_capacity(256);
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let row = line.trim_ascii();
        if row.starts_with(b"[") {
            active.clear();
            let Some(end) = row.iter().position(|b| *b == b']') else {
                continue;
            };
            let section = &row[..=end];
            for (i, (marker, _)) in requested.iter().enumerate() {
                if section.eq_ignore_ascii_case(marker) {
                    active.push(i);
                }
            }
            continue;
        }
        if active.is_empty() || !matches!(row.first(), Some(b'"' | b'@')) {
            continue;
        }
        let Some(end) = row.iter().position(|b| *b == b'=') else {
            continue;
        };
        let name = row[..end].trim_ascii_end();
        for &i in &active {
            if name.eq_ignore_ascii_case(&requested[i].1) {
                ensure!(results[i].is_none(), "전용 설정에 중복 등록값이 있습니다");
                let data = row[end + 1..].trim_ascii_start();
                ensure!(data.len() <= 64 * 1024, "등록값이 너무 깁니다");
                results[i] = Some(data.to_vec());
            }
        }
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unique_values_are_case_insensitive_and_local_to_the_requested_section() {
        let mut input=&b"[Other] 4\n\"Family\"=\"unrelated\"\n[Wine\\\\FONTS] 5\n\"family\"=\"a=b\"\n@=\"default\"\n[Wine\\\\Fonts2] 6\n\"FAMILY\"=\"unrelated\"\n"[..];
        let result = collect(
            &mut input,
            &[
                (r"Wine\Fonts", "Family"),
                (r"Wine\Fonts", "@"),
                ("Missing", "Family"),
            ],
        )
        .unwrap();
        assert_eq!(
            result,
            vec![
                Some(b"\"a=b\"".to_vec()),
                Some(b"\"default\"".to_vec()),
                None
            ]
        );
    }
    #[test]
    fn an_earlier_correct_setting_cannot_hide_a_duplicate() {
        for extra in [
            "\"Graphics\"=\"x11\"",
            "\"GRAPHICS\"=\"wayland\"",
            "[WINE] 4\n\"Graphics\" = \"wayland\"",
        ] {
            let input = format!("[Wine] 1\n\"Graphics\"=\"x11\"\n{extra}\n");
            assert!(collect(&mut input.as_bytes(), &[("Wine", "Graphics")]).is_err());
        }
    }
}
