//! Match the automatic comic viewer's bounded image and continuity checks.
//! Only run for the automatic view. No page is extracted to disk.
use super::*;
use std::time::{Duration,Instant};

type Edge=[f32;192];
const SAMPLE:u64=16*1024*1024;

struct Slice {
    index:usize,
    w:f64,
    h:f64,
    bytes:u64,
    ends:Option<(Edge,Edge)>,
}

impl Slice {
    fn ratio(&self)->f64 {self.h/self.w}
}

fn picks(count:usize)->Vec<usize> {
    match count {
        0=>vec![],
        1=>vec![0],
        2..=13=>(1..count).collect(),
        _=>(0..4).flat_map(|i|{
            let first=1+((count-4)*i+1)/3;
            first..first+3
        }).collect(),
    }
}

fn median(iter:impl Iterator<Item=f64>)->f64 {
    let mut sorted=iter.collect::<Vec<_>>();
    sorted.sort_unstable_by(f64::total_cmp);
    sorted.get(sorted.len()/2).copied().unwrap_or_default()
}

fn content(samples:&[Slice])->&[Slice] {
    if samples.len()<8 {return samples;}
    let last=samples.last().unwrap();
    let delta=(last.w/median(samples.iter().map(|s|s.w))-1.).abs();
    if (last.ratio()<=1.5 && delta>0.05) || (last.ratio()<0.2 && delta<=0.02) {
        &samples[..samples.len()-1]
    } else {samples}
}

fn tall(s:&[Slice],mean:f64)->bool {
    let n=s.len();
    if n==0 {return false;}
    let ratio=median(s.iter().map(Slice::ratio));
    let w=median(s.iter().map(|p|p.w));
    if s.iter().filter(|p|(p.w/w-1.).abs()<=0.05).count()*10>=9*n
        && (if n<=2 {s.iter().all(|p|p.ratio()>=4.)} else {
            ratio>=3.2 && s.iter().filter(|p|p.ratio()>=2.8).count()*10>=9*n
        }) {return true;}
    if n<8 || !(mean>128.*1024. && mean<=200.*1024.) {return false;}
    if ratio>=2. && s.iter().filter(|p|p.ratio()>=1.8).count()*10>=9*n {return true;}
    let body=s.iter().filter(|p|p.h>=p.w).collect::<Vec<_>>();
    if body.len()<8 {return false;}
    let typical=median(body.iter().map(|s|s.ratio()));
    body.iter().filter(|p|p.ratio()<=typical*0.85 || p.ratio()>=typical*1.15).count()>=2
}

fn read_edges(bytes:&[u8],s:&Slice)->Option<(Edge,Edge)> {
    if bytes.len()>4*1024*1024 || s.w*s.h>8_000_000. || s.w.max(s.h)>4096. || s.h<2. {return None;}
    let decode=decoder(bytes).ok()?;
    if decode.dimensions()!=(s.w as u32,s.h as u32) {return None;}
    let pixels=DynamicImage::from_decoder(decode).ok()?.into_rgba8();
    let edge=|y:u32|->Option<Edge>{
        let mut result=[0.;192];
        for i in 0..64 {
            let x=(s.w*(0.04+0.92*(i as f64+0.5)/64.)) as u32;
            let a=pixels.get_pixel(x,y);
            let b=pixels.get_pixel(x,y+1);
            if a[3]<250 || b[3]<250 {return None;}
            for c in 0..3 {result[i*3+c]=(a[c] as f32+b[c] as f32)/2.;}
        }
        Some(result)
    };
    Some((edge(0)?,edge(pixels.height()-2)?))
}

fn distance(a:&Edge,b:&Edge)->f32 {
    a.iter().zip(b).map(|(a,b)|(a-b).abs()).sum::<f32>()/(192.*255.)
}

fn informative(a:&Edge)->bool {
    let shades:[f32;64]=std::array::from_fn(|i|(a[i*3]+a[i*3+1]+a[i*3+2])/3.);
    let mean=shades.iter().sum::<f32>()/64.;
    let variance=shades.iter().map(|v|(v-mean).powi(2)).sum::<f32>()/64.;
    variance>=18.*18. && shades.windows(2).filter(|w|(w[1]-w[0]).abs()>=10.).count()>=8
}

#[derive(Default)]
struct Matches<'a> {
    distinct:Vec<&'a Edge>,
    regions:u8,
    count:usize,
}

impl<'a> Matches<'a> {
    fn add(&mut self,region:usize,edge:&'a Edge) {
        if self.distinct.iter().all(|a|distance(a,edge)>0.08) {self.distinct.push(edge);}
        self.regions|=1<<region;
        self.count+=1;
    }
    fn enough(&self,pairs:usize,minimum:usize,percent:usize)->bool {
        self.count>=minimum && self.count*100>=pairs*percent
            && self.regions.count_ones()>=2 && self.distinct.len()>=3
    }
}

fn connected(count:usize,s:&[Slice],names:&str)->bool {
    if s.len()<8 {return false;}
    let width=median(s.iter().map(|p|p.w));
    if s.iter().any(|p|(p.w/width-1.).abs()>0.02 || !(0.2..=2.5).contains(&p.ratio())) {return false;}
    let mut strong=Matches::default();
    let mut close=Matches::default();
    let mut pairs=0;
    for (i,p) in s.windows(2).enumerate() {
        let (Some((top,left)),Some((right,bottom)))=(&p[0].ends,&p[1].ends) else {continue;};
        if p[0].index+1!=p[1].index || !informative(left) || !informative(right) {continue;}
        pairs+=1;
        let seam=distance(left,right);
        let region=if count<=13 {(p[0].index*3/count).min(2)}else{i/3};
        if seam<=0.09 && seam+0.025<distance(top,left)*0.5 && seam+0.025<distance(right,bottom)*0.5 {
            close.add(region,left);
            if seam<=0.045 {strong.add(region,left);}
        }
    }
    if close.count<3 {return false;}
    let names=names.nfc().collect::<String>();
    let chapter=regex::Regex::new(r"(?i)(?:\d+\s*화(?:\D|$)|(?:^|[\s_.(/-])(?:ch(?:apter)?|c)[\s_.-]*\d+)").unwrap().is_match(&names);
    let volume=regex::Regex::new(r"(?i)(?:\d+\s*권(?:\D|$)|(?:^|[\s_.(/-])(?:vol(?:ume)?|v)[\s_.-]*\d+)").unwrap().is_match(&names);
    let small=median(s.iter().map(|p|p.bytes as f64))<=384.*1024.;
    if strong.enough(pairs,if !volume && (chapter || small) {4}else{6},80) {return true;}
    if !small || volume {return false;}
    let height=median(s.iter().map(|p|p.h));
    let uniform=s.iter().filter(|p|(p.h/height-1.).abs()<=0.02).count()*10;
    let minimum=if chapter {3}else{4};
    if median(s.iter().map(Slice::ratio))>=2. && s.iter().filter(|p|p.ratio()>=1.8).count()*10>=9*s.len()
        && uniform>=8*s.len() && strong.count>=1 && close.enough(pairs,minimum,75) {return true;}
    s.iter().filter(|p|p.ratio()>=1.).count()*10>=9*s.len() && uniform>=9*s.len()
        && strong.regions.count_ones()>=2 && close.enough(pairs,minimum,100)
}

fn is_metadata(name:&str)->bool {
    name.rsplit(['/', '\\']).next().is_some_and(|n|n.eq_ignore_ascii_case("ComicInfo.xml"))
}

fn declared(archive:&mut Archive)->Option<bool> {
    const LIMIT:u64=1024*1024;
    let data=match archive {
        Archive::Zip(z)=>{
            let id=z.file_names().position(is_metadata)?;
            let file=z.by_index(id).ok()?;
            if file.size()>LIMIT || file.encrypted() || file.is_symlink() {return None;}
            let mut data=Vec::new();
            file.take(LIMIT+1).read_to_end(&mut data).ok()?;
            data
        }
        Archive::Seven(z)=>{
            let entry=z.archive().files.iter().find(|e|is_metadata(e.name()) && e.size()<=LIMIT)?;
            let name=entry.name().to_owned();
            z.read_file(&name).ok()?
        }
        Archive::Rar(z)=>{
            let id=z.members.iter().find(|m|!m.directory && is_metadata(&m.name) && m.size<=LIMIT)?.index;
            z.read(id,LIMIT).ok()?
        }
    };
    if data.len() as u64>LIMIT {return None;}
    let xml=roxmltree::Document::parse(std::str::from_utf8(&data).ok()?).ok()?;
    Some(xml.root_element().children().any(|c|c.is_element() &&
        matches!(c.tag_name().name().to_ascii_lowercase().as_str(),"manga"|"readingdirection") &&
        c.text().is_some_and(|s|s.trim().eq_ignore_ascii_case("webtoon"))))
}

fn classify(path:&Path,stop:&dyn Fn()->bool)->Option<bool> {
    let Content::Images(mut doc)=Document::open_while(path,Priority::Preview,stop).ok()? else {return None;};
    let directory=doc.lease.directory(Priority::Preview,stop).ok()?;
    if stop() {return None;}
    if declared(&mut doc.archive)==Some(true) {return Some(true);}
    let count=doc.pages.len();
    let mut lengths=Vec::with_capacity(count);
    let mut sum=0_u64;
    for page in &doc.pages {
        if stop() {return None;}
        let n=match &mut doc.archive {
            Archive::Zip(zip)=>zip.by_index_raw(page.id).ok()?.size(),
            Archive::Seven(reader)=>reader.archive().files[page.id].size(),
            Archive::Rar(reader)=>reader.members.get(page.id)?.size,
        };
        if n==0 {return None;}
        sum=sum.checked_add(n)?;
        lengths.push(n);
    }
    drop(directory);
    let mean=sum as f64/count as f64;
    if mean<=128.*1024. {return Some(true);}
    let indices=picks(count);
    if indices.iter().any(|&i|lengths[i]>SAMPLE)
        || indices.iter().map(|&i|lengths[i]).sum::<u64>()>2*SAMPLE {return None;}
    let mut samples=Vec::new();
    let mut data=Vec::new();
    for index in indices {
        if stop() || doc.pages[index].order.ends_with(".svg") {return None;}
        let bytes=doc.request(index,Priority::Preview,stop).ok()??;
        let size=dimensions(&bytes).ok()?;
        if size.w<160. || size.h<1. {return None;}
        samples.push(Slice{index,w:size.w as f64,h:size.h as f64,bytes:bytes.len() as u64,ends:None});
        data.push(bytes);
    }
    let body=content(&samples);
    if tall(body,mean) {return Some(true);}
    if body.len()<8 {return Some(false);}
    let len=body.len();
    let mut names=path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    for (s,bytes) in samples[..len].iter_mut().zip(data) {
        if stop() {return None;}
        s.ends=read_edges(&bytes,s);
        names.push(' ');
        names.push_str(&doc.pages[s.index].name);
    }
    Some(connected(count,&samples[..len],&names))
}

pub fn detect_webtoon(path:&Path,cancelled:impl Fn()->bool)->bool {
    let start=Instant::now();
    let stop=||cancelled() || start.elapsed()>=Duration::from_secs(5);
    classify(path,&stop).unwrap_or(false) && !stop()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slices(h:f64)->Vec<Slice> {
        (1..=10).map(|index|Slice{index,w:640.,h,bytes:240_000,ends:None}).collect()
    }

    #[test]
    fn covers_end_cards_and_the_middle_are_treated_like_the_desktop_reader() {
        assert_eq!(picks(1),[0]);
        assert_eq!(picks(4),[1,2,3]);
        assert_eq!(picks(60),[1,2,3,20,21,22,38,39,40,57,58,59]);
        let mut s=slices(2200.);
        s[9].w=1280.;
        s[9].h=720.;
        assert_eq!(content(&s).len(),9);
        assert!(tall(content(&s),500_000.));
        s[3].w=440.;
        assert!(!tall(content(&s),500_000.));
        let mut s=slices(1000.);
        assert!(!tall(&s,160_000.));
        s[3].h*=1.2;
        s[7].h*=1.2;
        assert!(tall(&s,160_000.));
        assert!(!tall(&s,300_000.));
        assert!(tall(&slices(2600.)[..2],500_000.));
        assert!(!tall(&slices(2400.)[..2],500_000.));
    }

    #[test]
    fn distinct_matching_seams_need_evidence_in_multiple_regions() {
        let edge=|i:usize|std::array::from_fn(|p|((i*31+p*(i*14+41))%256) as f32);
        let mut s=slices(900.);
        for (i,item) in s.iter_mut().enumerate() {item.ends=Some((edge(i),edge(i+1)));}
        assert!(connected(11,&s,"1화"));
        for item in &mut s[3..] {item.ends=None;}
        assert!(!connected(11,&s,"1화"));
        for item in &mut s {item.ends=Some(([250.;192],[250.;192]));}
        assert!(!connected(11,&s,"1화"));
    }
}
