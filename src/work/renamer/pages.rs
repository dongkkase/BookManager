use super::Options;
use crate::work::intake::Member;
use std::{collections::{BTreeMap,BTreeSet,HashMap},path::Path,sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone)]
pub struct Page {
    pub member:usize,
    pub manual:Option<String>,
    pub deleted:bool,
}

#[derive(Clone,Default)]
pub struct Pages {
    pub rows:Vec<Page>,
    pub active:usize,
    pub optimize:bool,
    pub strip:bool,
    pub deleted:usize,
    pub gaps:String,
    pub size:u64,
    pub cover:usize,
}

pub fn base(name:&str)->&str {name.rsplit(['\\','/']).next().unwrap_or(name)}

fn clean(name:&str,default:&str)->String {
    let s=name.replace(['\\','/',':','*','?','"','<','>','|'],"_");
    let text=s.trim_start_matches(|c:char|c.is_whitespace() || matches!(c,'.'|'_'|'-')).trim();
    if text.is_empty() {default.into()} else {text.to_string()}
}

// Consecutive decimal digit blocks in Unicode always come in runs of ten.
// Avoid expanding a range of a billion missing pages for a pair of bad scans.
fn decimal(c:char)->Option<u32> {
    if c.is_ascii_digit() {return c.to_digit(10);}
    static DIGIT:LazyLock<regex::Regex>=LazyLock::new(||regex::Regex::new(r"^\p{Nd}$").unwrap());
    let belongs=|c:char|DIGIT.is_match(c.encode_utf8(&mut [0;4]));
    if !belongs(c) {return None;}
    let mut offset=0;
    while char::from_u32(c as u32-offset-1).is_some_and(belongs) {offset+=1;}
    Some(offset%10)
}

fn gaps<'a>(names:impl Iterator<Item=&'a str>)->String {
    let mut groups:HashMap<String,BTreeSet<u64>>=HashMap::new();
    for name in names {
        let value=name.replace('\\',"/");
        let stem=value.rsplit_once('.').map_or(value.as_str(),|v|v.0).trim_end();
        let prefix=stem.trim_end_matches(|c:char|decimal(c).is_some());
        if prefix==stem {continue;}
        let Some(n)=stem[prefix.len()..].chars().try_fold(0u64,|n,c|n.checked_mul(10)?.checked_add(decimal(c)? as u64)) else {continue;};
        groups.entry(prefix.nfc().collect()).or_default().insert(n);
    }
    let mut ranges=BTreeMap::<u64,u64>::new();
    for pages in groups.values() {
        for (&a,&b) in pages.iter().zip(pages.iter().skip(1)) {
            if b-a>1 {ranges.entry(a+1).and_modify(|v|*v=(*v).max(b-1)).or_insert(b-1);}
        }
    }
    let mut merged=Vec::<(u64,u64)>::new();
    for (start,end) in ranges {
        if let Some((_,last))=merged.last_mut() && start<=*last+1 {*last=(*last).max(end);}
        else {merged.push((start,end));}
    }
    // Normal runs use the same comma-separated page numbers as the tooltip.
    // An isolated date or identifier must not allocate millions of page labels.
    const LIMIT: usize = 128;
    let mut labels = Vec::new();
    for (start, end) in merged {
        if labels.len() == LIMIT {
            return format!("{} …", labels.join(", "));
        }
        if end - start < (LIMIT - labels.len()) as u64 {
            labels.extend((start..=end).map(|n| n.to_string()));
        } else {
            labels.push(format!("{start}–{end}"));
        }
    }
    labels.join(", ")
}

impl Pages {
    pub fn new(members:&[Member])->Self {
        let mut pages = members.iter().enumerate().filter(|(_, m)| m.image)
            .map(|(i, m)| (leaf::comic::order_key(&m.name), i)).collect::<Vec<_>>();
        pages.sort_by(|a, b| leaf::comic::order(&a.0, &b.0).then(members[a.1].index.cmp(&members[b.1].index)));
        // A promoted cover takes precedence over an older Cover.* attachment.
        if !pages.first().is_some_and(|(name, _)| base(name).starts_with('!'))
            && let Some(i) = pages.iter().position(|(name, _)| base(name).starts_with("cover")) {
            pages[..=i].rotate_right(1);
        }
        let cover = leaf::comic::cover_index(pages.iter().map(|(name, _)| name.as_str()));
        let rows = pages.into_iter().map(|(_, member)| Page { member, manual: None, deleted: false }).collect::<Vec<_>>();
        Self {
            cover:rows.get(cover).map_or(0,|r|r.member),
            gaps:gaps(rows.iter().map(|p|members[p.member].name.as_str())),
            size:rows.iter().map(|p|members[p.member].size).sum(),
            rows,..Self::default()
        }
    }

    pub fn toggle(&mut self,index:usize) {
        if let Some(row)=self.rows.get_mut(index) {
            row.deleted = !row.deleted;
            row.manual=None;
            if row.deleted {self.deleted+=1;} else {self.deleted-=1;}
            self.active=index;
        }
    }

    pub fn move_to(&mut self,from:usize,to:usize,members:&[Member]) {
        if from>=self.rows.len() || to>=self.rows.len() {return;}
        if from!=to {
            let item=self.rows.remove(from);
            self.rows.insert(to,item);
            let name = base(&members[self.cover].name);
            let pinned = name.starts_with('!') || name.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("cover"))
                || name.rsplit_once('.').is_some_and(|(stem, _)| stem == "표지");
            if !pinned {
                let index = leaf::comic::cover_index(self.rows.iter().map(|r| members[r.member].name.as_str()));
                self.cover = self.rows[index].member;
            }
        }
        self.active=to;
    }

    pub fn offset(&self,i:usize)->usize {
        if self.deleted==0 {i} else {self.rows.iter().take(i).filter(|r|!r.deleted).count()}
    }

    pub fn count(&self)->usize {self.rows.len()-self.deleted}

    pub fn proposed(&self,index:usize,offset:usize,path:&Path,members:&[Member],opts:&Options)->String {
        let row=&self.rows[index];
        if row.deleted {return String::new();}
        if let Some(name)=&row.manual {return name.clone();}
        self.generated(index, offset, path, members, opts)
    }

    pub(super) fn generated(&self, index: usize, offset: usize, path: &Path, members: &[Member], opts: &Options) -> String {
        let row=&self.rows[index];
        let old=base(&members[row.member].name);
        let (stem,suffix)=old.rsplit_once('.').unwrap_or((old,"jpg"));
        let suffix=if opts.webp {"webp"} else {suffix};
        if opts.keep {return format!("{stem}.{suffix}");}
        let digits=match self.count() {0..=99=>2,100..=999=>3,_=>4};
        let n=opts.start.min(999999)+offset;
        let id=format!("{n:0digits$}");
        let name=match opts.pattern {
            1|3 if offset==0=>"Cover".to_string(),
            1|3=>format!("Page_{id}"),
            4=>format!("{}_{id}",clean(&opts.custom,"Custom")),
            _=>id,
        };
        if matches!(opts.pattern,2|3) {
            let part=path.file_stem().unwrap_or_default().to_string_lossy();
            // The pattern applies to the archive prefix only. Custom text and
            // manually entered names retain their spaces.
            let archive = clean(&part, "Archive").split_whitespace().collect::<Vec<_>>().join("_");
            format!("{archive}_{name}.{suffix}")
        } else {format!("{name}.{suffix}")}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_runs_group_by_folder_and_prefix_without_expanding_big_numbers() {
        assert_eq!(gaps(["1/A1.jpg","1/A５ .jpg","1/A٣.jpg","2/A1.jpg","1/B9.jpg"].into_iter()),"2, 4");
        assert_eq!(gaps(["1.png","8000000000.png"].into_iter()),"2–7999999999");
        assert_eq!(gaps(["2.png", "6.png", "b/4.png", "b/9.png"].into_iter()), "3, 4, 5, 6, 7, 8");
        assert!(gaps(["1.png","1.jpg","P4.jpg","2.jpeg","s/9.png"].into_iter()).is_empty());
    }

    #[test]
    fn promoted_covers_and_mixed_scans_keep_the_reader_order() {
        let entries = ["A10.jpg", "a2.JFIF", "Cover.png", "z/!03.png"]
            .map(|name| Member { name: name.into(), index: 0, image: true, nested: false, size: 2 });
        let mut pages = Pages::new(&entries);
        assert_eq!(pages.rows.iter().map(|r| r.member).collect::<Vec<_>>(), [3, 1, 0, 2]);
        assert_eq!(pages.cover, 3);
        pages.move_to(0, 3, &entries);
        assert_eq!(pages.cover, 3);
        let mixed = Pages::new(&entries[..2]);
        assert_eq!(mixed.rows[0].member, 1);
        assert_eq!(mixed.cover, 0);
    }

    #[test]
    fn unpinned_preview_follows_the_top_page_after_reordering() {
        let members = ["01.jpg", "02.png", "03.jpg"]
            .map(|name| Member { name: name.into(), index: 0, image: true, nested: false, size: 2 });
        let mut pages = Pages::new(&members);
        pages.move_to(0, 1, &members);
        assert_eq!(pages.cover, 1);
        pages.toggle(0);
        assert_eq!(pages.cover, 1);
        pages.move_to(2, 0, &members);
        assert_eq!(pages.cover, 2);
    }

    #[test]
    fn naming_uses_active_rows_and_keeps_manual_names_attached_to_their_original() {
        let members=["01.JPG","03.JPG","cover.jpeg"].map(|v|Member{name:v.into(),index:0,image:true,size:2,nested:false});
        let mut pages=Pages::new(&members);
        let path=Path::new("Book 1.cbz");
        let mut opts=Options{start:7,custom:"a:b".into(),..Default::default()};
        assert_eq!(pages.cover,2);
        for (i,expected) in ["07.jpeg","Cover.jpeg","Book_1_07.jpeg","Book_1_Cover.jpeg","a_b_07.jpeg"].iter().enumerate() {
            opts.pattern=i;
            assert_eq!(&pages.proposed(0,0,path,&members,&opts),expected);
        }
        opts.custom = "두 칸  유지".into();
        assert_eq!(pages.proposed(0, 0, path, &members, &opts), "두 칸  유지_07.jpeg");
        opts.pattern=3;
        let spaced = Path::new("00  씨앗　여행 01권.cbz");
        assert_eq!(pages.proposed(0, 0, spaced, &members, &opts), "00_씨앗_여행_01권_Cover.jpeg");
        assert_eq!(pages.proposed(1, 1, spaced, &members, &opts), "00_씨앗_여행_01권_Page_08.JPG");
        pages.toggle(1);
        assert_eq!(pages.proposed(1,1,path,&members,&opts),"");
        assert_eq!(pages.proposed(2,pages.offset(2),path,&members,&opts),"Book_1_Page_08.JPG");
        pages.rows[2].manual=Some("edited.jpg".into());
        pages.move_to(2,0,&members);
        assert_eq!(pages.cover, 2);
        assert_eq!(pages.proposed(0,0,path,&members,&opts),"edited.jpg");
        opts.keep=true;
        opts.webp=true;
        assert_eq!(pages.proposed(1,1,path,&members,&opts),"cover.webp");
    }
}
