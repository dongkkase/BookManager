use super::*;
use super::super::inspect::infer;

fn words(value:Option<&str>,needle:&str)->bool {
    value.unwrap_or("").split_whitespace().any(|w|w==needle)
}

impl Graph {
    pub fn container(&mut self,archive:&mut Archive,p:&Progress)->Result<()> {
        ensure!(!self.index.keys().any(|s|s.eq_ignore_ascii_case("META-INF/signatures.xml")
            || s.eq_ignore_ascii_case("META-INF/license.lcpl")),"서명되었거나 DRM으로 보호된 EPUB입니다.");
        let mime=*self.index.get("mimetype").context("mimetype이 없습니다.")?;
        ensure!(archive.read(mime,128)?==b"application/epub+zip","잘못된 EPUB mimetype입니다.");
        let container=*self.index.get("META-INF/container.xml").context("container.xml이 없습니다.")?;
        let bytes=archive.read(container,1<<20)?;
        let doc=xml(std::str::from_utf8(&bytes)?)?;
        ensure!(doc.root_element().has_tag_name("container"),"잘못된 EPUB 시작 문서입니다.");
        let mut size=0;
        for node in doc.descendants().filter(|n|n.has_tag_name("rootfile")) {
            ensure!(!p.stopped(),"작업 중단");
            let name=path("",node.attribute("full-path").context("패키지 경로가 없습니다.")?)?;
            let i=*self.index.get(&name).context("패키지 문서가 없습니다.")?;
            ensure!(self.packages.insert(name.clone()) && self.packages.len()<=16,"패키지가 너무 많거나 중복됩니다.");
            size+=archive.entries[i].size;
            ensure!(size<=TEXT,"패키지 문서 합계가 16 MiB를 넘습니다.");
            let data=archive.read(i,TEXT)?;
            self.package(&name,std::str::from_utf8(&data)?)?;
        }
        ensure!(!self.packages.is_empty(),"EPUB 패키지 경로를 확인할 수 없습니다.");
        if let Some(&i)=self.index.get("META-INF/encryption.xml") {
            let bytes=archive.read(i,1<<20)?;
            let doc=xml(std::str::from_utf8(&bytes)?)?;
            ensure!(doc.root_element().has_tag_name("encryption"),"보안 형식을 확인할 수 없습니다.");
            for data in doc.descendants().filter(|n|n.tag_name().name().eq_ignore_ascii_case("EncryptedData")) {
                let mut methods=data.descendants().filter(|n|n.has_tag_name("EncryptionMethod"));
                let mut links=data.descendants().filter(|n|n.has_tag_name("CipherReference"));
                let alg=methods.next().and_then(|n|n.attribute("Algorithm")).unwrap_or("");
                let target=path("",links.next().and_then(|n|n.attribute("URI")).context("보호 자료 경로가 없습니다.")?)?;
                let media=self.media.get(&target).map_or_else(||infer(&target),String::as_str);
                ensure!(matches!(alg,"http://www.idpf.org/2008/embedding"|"http://ns.adobe.com/pdf/enc#RC")
                    && methods.next().is_none() && links.next().is_none() && self.index.contains_key(&target)
                    && Kind::classify(media,&target)==Kind::Font,"DRM 보호 자료가 포함된 EPUB입니다.");
                self.encrypted.insert(target);
            }
            ensure!(!self.encrypted.is_empty(),"암호화 방식을 확인할 수 없습니다.");
        }
        Ok(())
    }

    fn package(&mut self,name:&str,text:&str)->Result<()> {
        ensure!(encoding(text),"패키지 문서의 인코딩을 지원하지 않습니다.");
        let doc=xml(text)?;
        let root=doc.root_element();
        let version=root.attribute("version").unwrap_or("");
        ensure!(root.has_tag_name("package") && matches!(version.split('.').next(),Some("2"|"3")) && version.len()<16,
            "EPUB 2 또는 3의 패키지 문서가 아닙니다.");
        if self.version.is_empty() || version.starts_with('2') {self.version=version.into();}
        let mut manifests=root.children().filter(|n|n.has_tag_name("manifest"));
        let manifest=manifests.next().context("자료 목록이 없습니다.")?;
        let mut spines=root.children().filter(|n|n.has_tag_name("spine"));
        let spine=spines.next().context("읽기 순서가 없습니다.")?;
        ensure!(manifests.next().is_none() && spines.next().is_none(),"자료 목록 또는 읽기 순서가 중복됩니다.");
        let mut required=HashSet::new();
        for n in spine.children().filter(|n|n.has_tag_name("itemref")) {
            required.insert(n.attribute("idref").context("본문 참조에 ID가 없습니다.")?);
            self.fixed|=words(n.attribute("properties"),"rendition:layout-pre-paginated");
        }
        ensure!(!required.is_empty(),"본문이 없습니다.");
        required.extend(spine.attribute("toc").filter(|s|!s.is_empty()));
        let mut ids=HashMap::new();
        for item in manifest.children().filter(|n|n.has_tag_name("item")) {
            let id=item.attribute("id").filter(|s|!s.is_empty()).context("자료 ID가 없습니다.")?;
            let raw=item.attribute("href").filter(|s|!s.is_empty() && !s.starts_with('/')).context("자료 경로가 없습니다.")?;
            let properties=item.attribute("properties");
            let critical=required.contains(id) || words(properties,"nav");
            if raw.starts_with("http://") || raw.starts_with("https://") {
                ensure!(!critical,"본문이나 목차가 EPUB 밖에 있습니다.");
                self.uncertain=true;
                ensure!(ids.insert(id,String::new()).is_none(),"자료 ID가 중복됩니다.");
                continue;
            }
            let target=path(name,raw)?;
            ensure!(ids.insert(id,target.clone()).is_none(),"자료 ID가 중복됩니다.");
            if !self.index.contains_key(&target) {
                ensure!(!critical,"본문 또는 탐색·목차 파일이 없습니다. {target}");
                self.missing.insert(format!("{name} → {target}"));
                continue;
            }
            let media_node=item.attribute_node("media-type");
            let media=media_node.as_ref().map(|a|a.value()).filter(|s|!s.is_empty()).unwrap_or_else(||infer(&target))
                .split(';').next().unwrap_or("").trim().to_ascii_lowercase();
            if let Some(old)=self.media.insert(target.clone(),media.clone()) {
                ensure!(old==media,"같은 자료의 미디어 유형이 다릅니다.");
            }
            if words(properties,"cover-image") {self.covers.insert(target.clone());}
            if words(properties,"scripted") {self.uncertain=true;}
            if critical || item.children().any(|n|n.is_element()) {self.used.insert(target.clone());}
            self.record(name,&target,item.range(),"");
            if Kind::classify(&media,&target)==Kind::Font {
                if let Some(a)=media_node {self.record(name,&target,a.range_value(),"font/woff");}
                else {self.skip_fonts.insert(target);}
            }
        }
        ensure!(required.iter().all(|id|ids.contains_key(id)),"본문 또는 목차 ID가 자료 목록에 없습니다.");
        for n in root.descendants().filter(Node::is_element) {
            if n.has_tag_name("meta") {
                self.fixed|=n.attribute("property")==Some("rendition:layout") && n.text().is_some_and(|s|s.trim()=="pre-paginated")
                    || n.attribute("name")==Some("fixed-layout") && n.attribute("content")==Some("true");
                if n.attribute("name")==Some("cover")
                    && let Some(target)=n.attribute("content").and_then(|v|ids.get(v)) {
                    self.covers.insert(target.clone());
                }
            }
            if n.has_tag_name("reference") && words(n.attribute("type"),"cover")
                && let Some(href)=n.attribute("href") && let Ok(target)=path(name,href) {
                self.covers.insert(target);
            }
            for a in n.attributes().filter(|a|matches!(a.name(),"idref"|"fallback"|"fallback-style"|"media-overlay"|"handler"|"toc"|"refines")) {
                for word in a.value().split_whitespace() {
                    if let Some(target)=ids.get(word.trim_start_matches('#')) {self.used.insert(target.clone());}
                }
            }
        }
        self.markup(name,text,&doc,true);
        Ok(())
    }
}
