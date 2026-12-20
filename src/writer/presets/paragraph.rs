use super::*;
use std::ops::Range;

#[derive(Serialize,Deserialize,Clone,Debug,PartialEq)]
#[serde(transparent)]
pub(crate) struct Format(pub Value);

impl Entry for Format {
    const FILE:&'static str="paragraph-formats.json";
    const KEY:&'static str="formats";
    const LIMIT:usize=512<<10;
    const ID:&'static str="pf_";
    fn id(&self)->&str {self.0["id"].as_str().unwrap_or_default()}
    fn name(&self)->&str {self.0["name"].as_str().unwrap_or_default()}
    fn description(&self)->&str {self.0["description"].as_str().unwrap_or_default()}
    fn validate(&self)->Result<()> {
        let a=&self.0;
        ensure!(validation::paragraph_format(a) && a["base"].is_string() && a["font"].is_string()
            && a["indentLevel"].is_number(),"이름과 문단 형식의 설정 범위를 확인하세요.");
        Ok(())
    }
}

impl Format {
    pub fn new()->Self {
        Self(json!({"id":uid("pf"),"name":"","description":"","base":"paragraph","font":"inherit",
            "fontSize":null,"bold":null,"italic":null,"color":null,"backgroundColor":null,
            "lineHeight":null,"spaceBefore":null,"spaceAfter":null,"firstLineIndent":null,
            "alignment":null,"indentLevel":0}))
    }

    pub fn capture(flow:&Flow,at:usize)->Self {
        let row=flow.row(at);
        let n=&row.node;
        let mut v=Self::new().0;
        if let Some(style)=n.attrs["paragraphFormat"].as_object() {
            for (k,value) in style {
                if !matches!(k.as_str(),"id"|"name"|"description") {v[k]=value.clone();}
            }
        }
        if n.kind=="heading" {v["base"]=json!(format!("heading{}",n.attrs["level"]));}
        v["alignment"]=n.attrs["textAlign"].clone();
        v["indentLevel"]=json!(n.attrs["indentLevel"].as_u64().unwrap_or(0));
        v["firstLineIndent"]=n.attrs["firstLineIndent"].clone();
        for m in row.marks(at) {
            match m.kind.as_str() {
                "bold"|"italic"=>v[&m.kind]=json!(true),
                "textStyle"=>{
                    if let Some(font)=m.attrs["fontFamily"].as_str() {
                        v["font"]=json!(if matches!(font,"serif"|"sans-serif"|"monospace") {font} else {"inherit"});
                    }
                    for key in ["color","backgroundColor"] {
                        if m.attrs[key].is_string() {v[key]=m.attrs[key].clone();}
                    }
                    let size=&m.attrs["fontSize"];
                    if let Some(s)=size.as_u64().or_else(||size.as_str()?.trim_end_matches("px").parse().ok()) {
                        v["fontSize"]=json!(s.clamp(10,72));
                    }
                }
                _=>{}
            }
        }
        Self(v)
    }

    pub fn apply(&self,flow:&Flow,root:&mut Arc<Node>,r:Range<usize>)->Result<()> {
        self.validate()?;
        ensure!(r.start<=r.end && r.end<=flow.text.len_bytes(),"선택 범위를 확인하세요.");
        let form=&self.0;
        let level=form["base"].as_str().and_then(|s|s.strip_prefix("heading")).and_then(|v|v.parse::<u8>().ok());
        let mut next=root.clone();
        let mut changed=false;
        for row in &flow.rows[flow.selected_rows(&r)] {
            if !matches!(row.node.kind.as_str(),"paragraph"|"heading") {continue;}
            if level.is_some() && let Some((&0,parent))=row.path.split_last()
                && root.at(parent).is_some_and(|p|p.kind=="listItem") {
                bail!("목록의 첫 문단은 제목으로 바꿀 수 없습니다. 먼저 목록을 해제하세요.");
            }
            let n=Node::edit(&mut next,&row.path)?;
            n.kind=if level.is_some() {"heading"} else {"paragraph"}.into();
            if let Some(attrs)=n.attrs.as_object_mut() {
                for k in ["level","blockStyle","textAlign","firstLineIndent"] {attrs.remove(k);}
            }
            if let Some(l)=level {n.attrs["level"]=json!(l);}
            n.attrs["paragraphFormat"]=form.clone();
            n.attrs["indentLevel"]=form["indentLevel"].clone();
            if !form["alignment"].is_null() {n.attrs["textAlign"]=form["alignment"].clone();}
            if !form["firstLineIndent"].is_null() {n.attrs["firstLineIndent"]=form["firstLineIndent"].clone();}
            changed=true;
        }
        ensure!(changed,"본문이나 제목을 선택하세요.");
        *root=next;
        Ok(())
    }
}
