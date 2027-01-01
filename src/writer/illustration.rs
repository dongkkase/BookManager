//! Display changes keep the original pixels. A pixel edit registers a new
//! asset and updates just the selected occurrence.
use super::*;

pub(crate) enum Change {
    Width(f64,bool),
    Unit(bool),
    Align(&'static str),
    Wrap(&'static str),
    Caption(String),
    Alt(String),
    Description { alt: String, decorative: bool },
    Decorative(bool),
    Replace(String),
}

pub(crate) fn convert_width(value: f64, from_pixels: bool, pixels: bool, paper: f64) -> f64 {
    let converted = if from_pixels == pixels || paper <= 0. { value }
        else if pixels { value / 100. * paper } else { value / paper * 100. };
    ((converted * 100.).round() / 100.).clamp(1., if pixels { 8192. } else { 100. })
}

fn resize(n:&mut Node,value:f64,px:bool,paper:f64)->Result<()> {
    let max=if px {8192.} else {100.};
    ensure!((1.0..=max).contains(&value),"너비는 1~{max} 사이로 입력하세요.");
    let max=if matches!(n.attr("textWrap"),"left"|"right") {if px {(paper*0.5).floor().clamp(1.,max)} else {50.}} else {max};
    let value = value.clamp(1., max);
    n.attrs["width"] = if value.fract() == 0. { json!(value as u64) } else { json!(value) };
    n.attrs["widthUnit"]=json!(if px {"px"} else {"%"});
    Ok(())
}

pub(crate) fn apply(root:&mut Arc<Node>,path:&[usize],paper:f64,change:Change)->Result<()> {
    ensure!(paper.is_finite() && paper>0.,"본문 폭을 확인하세요.");
    let n=Node::edit(root,path)?;
    ensure!(n.kind=="image","선택한 위치에 이미지가 없습니다.");
    match change {
        Change::Width(value,px)=>resize(n,value,px,paper)?,
        Change::Unit(px)=>{
            let value = n.attrs["width"].as_f64().unwrap_or(100.);
            let width = convert_width(value, n.attr("widthUnit") == "px", px, paper);
            resize(n, width, px, paper)?;
        }
        Change::Align(align)=>{
            ensure!(matches!(align,"left"|"center"|"right"),"그림 정렬을 확인하세요.");
            n.attrs["align"]=json!(align);
            n.attrs["textWrap"]=json!("none");
        }
        Change::Wrap(side)=>{
            ensure!(matches!(side,"left"|"right"),"글이 흐를 방향을 확인하세요.");
            let value=n.attrs["width"].as_f64().unwrap_or(100.);
            let px=n.attr("widthUnit")=="px";
            n.attrs["textWrap"]=json!(side);
            resize(n,value,px,paper)?;
        }
        Change::Caption(text)=>n.attrs["caption"]=json!(text),
        Change::Alt(text)=>n.attrs["alt"]=json!(text),
        Change::Description { alt, decorative } => {
            n.attrs["alt"] = json!(alt);
            n.attrs["decorative"] = json!(decorative);
        }
        Change::Decorative(value)=>n.attrs["decorative"]=json!(value),
        Change::Replace(id)=>n.attrs["assetId"]=json!(id),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_width_survives_numeric_entry_and_unit_changes() -> Result<()> {
        let mut root = Node::doc(vec![Node::leaf("image", json!({"assetId":"a_i","width":99,"widthUnit":"%"}))]);
        let mut change = |op| -> Result<f64> {
            apply(&mut root, &[0], 650., op)?;
            Ok(root.content[0].attrs["width"].as_f64().unwrap())
        };
        assert_eq!(change(Change::Unit(true))?, 643.5);
        assert_eq!(change(Change::Unit(false))?, 99.);
        assert_eq!(change(Change::Width(37.25, false))?, 37.25);
        assert_eq!(change(Change::Unit(true))?, 242.13);
        assert_eq!(change(Change::Unit(false))?, 37.25);
        assert_eq!(change(Change::Width(8192., true))?, 8192.);
        assert_eq!(change(Change::Unit(false))?, 100.);
        assert_eq!(convert_width(150., false, false, 650.), 100.);
        assert_eq!(convert_width(0., true, true, 650.), 1.);
        Ok(())
    }

    #[test]
    fn display_unit_and_wrapping_only_touch_one_instance()->Result<()> {
        let source=Node::leaf("image",json!({"assetId":"a_i","align":"center","width":80,"alt":"설명"}));
        let mut root=Node::doc(vec![source.clone(),source.clone()]);
        let mut edit=|op|->Result<_> {
            apply(&mut root,&[1],640.,op)?;
            Ok(root.content[1].clone())
        };
        assert_eq!(edit(Change::Unit(true))?.attrs["width"],512);
        assert_eq!(edit(Change::Wrap("left"))?.attrs["width"],320);
        assert_eq!(edit(Change::Unit(false))?.attrs["width"],50);
        assert_eq!(edit(Change::Align("center"))?.attrs["textWrap"],"none");
        assert!(edit(Change::Width(8193.,true)).is_err());
        assert!(edit(Change::Width(101.,false)).is_err());
        assert_eq!(edit(Change::Caption("그림".into()))?.attr("alt"),"설명");
        let described = edit(Change::Description { alt: "새 설명".into(), decorative: true })?;
        assert_eq!(described.attr("alt"), "새 설명");
        assert_eq!(described.attrs["decorative"], true);
        assert_eq!(edit(Change::Replace("a_new".into()))?.attr("caption"),"그림");
        assert_eq!(root.content[0],source);
        Ok(())
    }
}
