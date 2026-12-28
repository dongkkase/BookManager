use super::*;
use regex::Regex;
use std::sync::LazyLock;
use url::Url;

static BREAK:LazyLock<Regex>=LazyLock::new(||Regex::new(r"(?i)<(?:\s*br\s*/?\s*|/\s*p\s*)>").unwrap());
static GAP:LazyLock<Regex>=LazyLock::new(||Regex::new(r"\n{3,}").unwrap());

pub(super) fn plain(value:&str,length:usize)->String {
    let clean=value.trim().chars().filter(|&c|!c.is_control() || matches!(c,'\t'|'\n'|'\r')).take(length).collect::<String>();
    GAP.replace_all(&clean.replace("\r\n","\n").replace('\r',"\n"),"\n\n").into_owned()
}

pub(super) fn html(source:&str)->String {
    let raw=source.chars().take(1<<18).collect::<String>();
    let text=BREAK.replace_all(&raw,"\n");
    let dom=scraper::Html::parse_fragment(&text);
    plain(&dom.root_element().text().collect::<String>(),65536)
}

pub(super) fn txt(v:&Value)->&str {v.as_str().unwrap_or_default().trim()}

pub(super) fn val(v:&Value)->String {
    if v.is_number() {v.to_string()} else {txt(v).to_owned()}
}

pub(super) fn first<'a>(args:&[&'a str])->&'a str {
    args.iter().copied().find(|v|!v.trim().is_empty()).unwrap_or_default().trim()
}

pub(super) fn required(v:&Value)->Result<&[Value]> {
    v.as_array().map(Vec::as_slice).context("제공처의 목록 형식이 달라졌습니다.")
}

pub(super) fn array(v:&Value)->&[Value] {v.as_array().map(Vec::as_slice).unwrap_or_default()}

pub(super) fn list<'a>(values:impl Iterator<Item=&'a str>)->String {
    let mut seen=HashSet::new();
    values.map(str::trim).filter(|v|!v.is_empty() && seen.insert(*v)).take(100).collect::<Vec<_>>().join(", ")
}

pub(super) fn names(v:&Value)->String {
    if v.is_string() {return txt(v).into();}
    if v.is_object() {return txt(&v["name"]).into();}
    list(array(v).iter().map(|x|first(&[txt(x),txt(&x["name"])])))
}

pub(super) fn numeric_id(v:&Value)->Option<String> {
    let id=val(v);
    if id.starts_with('0') || id.is_empty() || id.len()>32 || !id.bytes().all(|v|v.is_ascii_digit()) {None} else {Some(id)}
}

pub(super) fn slug(s:&str)->bool {
    !s.is_empty() && s.len()<=192 && s.bytes().all(|c|c.is_ascii_alphanumeric() || matches!(c,b'-'|b'_'))
}

pub(super) fn isbn(v:&Value)->String {
    let mut fallback=String::new();
    for item in array(v).iter().chain(std::iter::once(v)) {
        let id=first(&[txt(item),txt(&item["identifier"])]).replace([' ','-'],"");
        if id.len()==13 && id.bytes().all(|b|b.is_ascii_digit()) {return id;}
        if id.len()==10 && id.bytes().enumerate().all(|(i,c)|c.is_ascii_digit() || i==9 && c.eq_ignore_ascii_case(&b'X')) {fallback=id;}
    }
    fallback
}

pub(super) fn language(value:&str)->&str {
    let code=value.trim().trim_start_matches("/languages/");
    match code.to_ascii_lowercase().as_str() {
        "kor"|"한국어"|"korean"=>"ko","jpn"|"japanese"=>"ja","chi"|"zho"|"chinese"=>"zh",
        "eng"|"english"=>"en","fre"|"fra"|"french"=>"fr","ger"|"deu"|"german"=>"de",
        "ita"|"italian"=>"it","spa"|"spanish"=>"es","por"|"portuguese"=>"pt","rus"|"russian"=>"ru",
        "pol"|"polish"|"polski"=>"pl","dut"|"nld"|"dutch"=>"nl",
        v if (2..=3).contains(&v.len()) && v.bytes().all(|c|c.is_ascii_alphabetic())=>code,_=>"",
    }
}

fn hosts(p:Provider)->&'static [&'static str] {
    use Provider::*;
    match p {
        Ridi=>&["ridibooks.com","ridi.com","ridi.io","ridicdn.net","ridi-cdn.com"],
        Munpia=>&["munpia.com"],Kmas=>&["kmas.or.kr"],Yes24=>&["yes24.com"],
        Google=>&["books.google.com","books.google.co.kr","books.googleusercontent.com","books.google.co.jp","books.google.co.uk"],
        Anilist=>&["anilist.co","anilistcdn.com"],MangaBaka=>&["mangabaka.org","cdn.mangabaka.dev","images.mangabaka.dev"],
        Vine=>&["comicvine.gamespot.com"],Goodreads=>&["goodreads.com","gr-assets.com","media-amazon.com"],
        Hardcover=>&["hardcover.app","hardcover.imgix.net"],OpenLibrary=>&["openlibrary.org"],
        Itunes=>&["mzstatic.com","itunes.apple.com","books.apple.com"],Kobo=>&["kobo.com","koboimages.com"],
        Lubimy=>&["lubimyczytac.pl"],Ranobe=>&["ranobedb.org"],
        Audible|AudNexus|Amazon|Libro=>&["media-amazon.com","ssl-images-amazon.com","amazon.com","libro.fm",
            "audible.com","audible.ca","audible.co.uk","audible.de","audible.es","audible.it","audible.fr",
            "audible.co.jp","audible.com.au","audible.in","audnex.us"],
        Library|Unified=>&[],
    }
}

pub(super) fn trusted(p:Provider,value:&str)->Option<String> {
    let value=value.trim();
    if value.is_empty() || value.len()>4096 || value.chars().any(|c|c.is_control() || c=='\\') {return None;}
    let mut link=if value.starts_with("//") {Url::parse(&format!("https:{value}")).ok()?} else {Url::parse(value).ok()?};
    if !matches!(link.scheme(),"https"|"http") || link.port().is_some() || !link.username().is_empty() || link.password().is_some() {return None;}
    let h=link.host_str()?;
    if !hosts(p).iter().any(|&name|h==name || h.strip_suffix(name).is_some_and(|s|s.ends_with('.'))) {return None;}
    if link.query_pairs().any(|(k,_)|matches!(k.to_ascii_lowercase().as_str(),"api_key"|"key"|"access_token"|"authorization")) {return None;}
    link.set_scheme("https").ok()?;
    Some(link.into())
}

impl Hit {
    pub(super) fn identified(provider:Provider,id:String,title:&str)->Option<Self> {
        if title.trim().is_empty() || id.trim().is_empty() || id.len()>240 {return None;}
        let mut result=Self::new(provider,title);
        result.id=id;
        Some(result)
    }

    pub(super) fn set(&mut self,k:Key,v:&Value) {self.put(k,&val(v));}

    pub(super) fn positive(&mut self,k:Key,v:&Value) {
        if let Ok(n)=val(v).parse::<u64>() && n>0 {self.put(k,&n.to_string());}
    }

    pub(super) fn link(&mut self,url:&str) {
        if let Some(v)=trusted(self.provider,url) {
            self.put("web",&v);
            self.link=v;
        }
    }

    pub(super) fn cover(&mut self,value:&str) {
        if let Some(v)=trusted(self.provider,value) && self.covers.len()<3 && !self.covers.contains(&v) {
            self.covers.push(v);
        }
    }

    pub(super) fn score(&mut self,v:&Value,max:f64) {
        use Provider::*;
        if let Ok(n)=val(v).replace(',',".").parse::<f64>()
            && (n>0. || n==0. && self.provider==MangaBaka) && n<=max && max.is_finite() && max>0. {
            let rating=match self.provider {
                Hardcover|OpenLibrary|Itunes|Google|Audible|AudNexus=>n*(10./max),
                MangaBaka=>(n*10.).round()/100.,
                _=>(n*100./max).round()/10.,
            };
            let label=if self.provider==MangaBaka {(n*100.).round()/100.} else {n};
            self.score=format!("{label} / {max}");
            self.put("rating",&rating.to_string());
        }
    }

    pub(super) fn date(&mut self,value:&str) {
        let value=value.trim();
        if value.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
            if let Ok(date)=chrono::NaiveDate::parse_from_str(value,"%B %e, %Y") {
                self.date(&date.to_string());
            } else if let Ok(date)=chrono::NaiveDate::parse_from_str(&format!("{value} 1"),"%B %Y %e") {
                self.date(&date.format("%Y-%m").to_string());
            }
            return;
        }
        let mut date=value.split(['T',' ']).next().unwrap_or("").replace(['.','/'],"-");
        if date.len()==8 && date.bytes().all(|c|c.is_ascii_digit()) {
            date=format!("{}-{}-{}",&date[..4],&date[4..6],&date[6..]);
        }
        let mut parts=date.split('-');
        let Some(y)=parts.next().filter(|v|v.len()==4).and_then(|s|s.parse::<i32>().ok()).filter(|y|(1..9999).contains(y)) else {return;};
        let year=y.to_string();
        if get(&self.fields,"year")!=year {
            self.fields.remove("month");
            self.fields.remove("day");
        }
        self.put("year",&year);
        let Some(m)=parts.next().and_then(|s|s.parse::<u32>().ok()).filter(|n|(1..=12).contains(n)) else {return;};
        let month=m.to_string();
        if get(&self.fields,"month")!=month {self.fields.remove("day");}
        self.put("month",&month);
        if let Some(d)=parts.next().and_then(|s|s.parse::<u32>().ok()) && chrono::NaiveDate::from_ymd_opt(y,m,d).is_some() {
            self.put("day",&d.to_string());
        }
    }

    pub(super) fn aliases(&mut self,values:&Value) {
        self.aliases.extend(array(values).iter().filter_map(Value::as_str).take(24).map(|v|plain(v,2048)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratings_keep_catalog_precision_and_distinguish_unrated_books() {
        use Provider::*;
        for (provider,value,max,expected) in [(Hardcover,4.3325,5.,"8.665"),(OpenLibrary,4.321,5.,"8.642"),
            (MangaBaka,89.4,100.,"8.94"),(MangaBaka,0.,100.,"0"),(Ridi,0.,5.,""),(Kobo,4.53,5.,"9.1")] {
            let mut h=Hit::new(provider,"Book");
            h.score(&json!(value),max);
            assert_eq!(get(&h.fields,"rating"),expected,"{provider:?}");
        }
    }

    #[test]
    fn provenance_limits_and_dates_are_checked_before_presentation() {
        let mut item=Hit::new(Provider::OpenLibrary,"Test");
        for url in ["https://openlibrary.org.fake.test","https://user@openlibrary.org",
            "https://openlibrary.org?api_key=x","file:///book.jpg","https://127.0.0.1/book.jpg"] {
            item.cover(url);
        }
        assert!(item.covers.is_empty());
        item.cover("http://covers.openlibrary.org/b/42");
        assert_eq!(item.covers,["https://covers.openlibrary.org/b/42"]);
        item.date("20210229");
        assert_eq!(get(&item.fields,"month"),"2");
        assert!(!item.fields.contains_key("day"));
        item.date("August 1, 1978");
        assert_eq!((&*item.fields["year"],&*item.fields["month"],&*item.fields["day"]),("1978","8","1"));
        item.date("Aug 26, 2003");
        assert_eq!(&item.fields["day"],"26");
        item.date("2003");
        assert_eq!(&item.fields["day"],"26");
        item.date("2003-02");
        assert!(!item.fields.contains_key("day"));
        item.date("2004");
        assert!(!item.fields.contains_key("month"));
        assert_eq!(html("이야기 &amp; 책<br>Sam"),"이야기 & 책\nSam");
    }
}
