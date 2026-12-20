use std::sync::OnceLock;

pub fn all()->&'static [(&'static str,&'static str)] {
    static LIST:OnceLock<Vec<(&str,&str)>>=OnceLock::new();
    LIST.get_or_init(||{
        let mut entries=vec![
            ("BookManager · MIT License",include_str!("../../LICENSE")),
            ("GPUI",include_str!("../../assets/GPUI-LICENSE.txt")),
            ("Lucide",include_str!("../../assets/Lucide-LICENSE.txt")),
            ("Noto Sans KR",include_str!("../../assets/NotoSansKR-OFL.txt")),
            ("뷰어 글꼴 · SIL Open Font License",include_str!("../../assets/ViewerFonts-OFL.txt")),
            ("Unicode",include_str!("../../assets/UNICODE-LICENSE.txt")),
        ];
        for (intro,doc) in [("구성 요소",include_str!("../../THIRD_PARTY_NOTICES.md")),
            ("기존 앱의 고지",include_str!("../../backup/legacy2/THIRD_PARTY_NOTICES.md"))] {
            let mut sections=doc.split("\n## ");
            if let Some(first)=sections.next().map(str::trim).filter(|s|s.lines().count()>1){entries.push((intro,first));}
            for entry in sections {
                if let Some((title,text))=entry.split_once('\n'){entries.push((title.trim(),text.trim()));}
            }
        }
        entries
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn includes_current_and_archived_acknowledgments() {
        let list=super::all();
        assert!(list[0].1.contains("Permission is hereby granted"));
        assert!(list.iter().any(|row|row.0=="Cargo 패키지"));
        assert!(list.iter().any(|row|row.0=="CSS Tree"));
        assert!(list.iter().all(|row|!row.1.is_empty()));
    }
}
