use super::*;
use serde_json::json;

fn screens()->[Screen;2]{
    let home=Rect{x:10,y:30,width:1490,height:900};
    let second=Rect{x:0,y:25,width:1900,height:1120};
    [
        Screen{id:DisplayId::new(1),uuid:"main".into(),work:home,desktop:home},
        Screen{id:DisplayId::new(2),uuid:"external".into(),work:second,desktop:Rect{x:-1920,y:-75,..second}},
    ]
}

#[test]
fn imported_desktop_points_are_converted_to_display_local_bounds_by_window_kind(){
    let mut state=Positions::default();
    let displays=screens();
    state.fill(&json!({"x":82,"y":60,"width":930,"height":610,"is_maximized":true,
        "viewer_x":-1810,"viewer_y":100,"viewer_width":1100,"viewer_height":815,
        "audio_viewer_x":110,"audio_viewer_y":145,"audio_viewer_width":800,"audio_viewer_height":650,
        "audio_viewer_is_maximized":true,"api_keys":{"sentinel":"private"}}),&displays);
    let main=saved(Main,state.0[0].as_ref().unwrap(),&displays);
    let reader=saved(Reader,state.0[1].as_ref().unwrap(),&displays);
    let audio=saved(Audio,state.0[2].as_ref().unwrap(),&displays);
    assert_eq!(main.normal,Rect{x:82,y:60,width:930,height:610});
    assert_eq!(main.target,displays[0].id);
    assert_eq!(reader.normal,Rect{x:110,y:200,width:1100,height:815});
    assert_eq!(reader.target,displays[1].id);
    assert_eq!(audio.normal,Rect{x:110,y:145,width:800,height:650});
    assert!(audio.maximized && main.maximized && !reader.maximized);
    assert!(!serde_json::to_string(&state).unwrap().contains("private"));
}

#[test]
fn display_id_survives_reordering_and_dpi_change_and_missing_display_recenters(){
    let [a,mut b]=screens();
    let old=Position{display:b.uuid.clone(),normal:Rect{x:42,y:61,width:960,height:610},border:[0,28],maximized:true};
    b.id=DisplayId::new(4);
    b.work=Rect{x:1400,y:10,width:1024,height:640};
    let restored=saved(Main,&old,&[b,a.clone()]);
    assert_eq!(restored.target,DisplayId::new(4));
    assert_eq!(restored.normal,Rect{x:1442,y:12,width:960,height:610});
    assert!(restored.maximized);
    let home=saved(Main,&old,&[a]);
    assert_eq!(home.normal,Rect{x:275,y:161,width:960,height:610});
    assert!(home.maximized);
}

#[test]
fn repeated_open_measure_save_does_not_accumulate_titlebar_pixels_or_replace_unzoomed_bounds(){
    let screens=screens();
    let area=&screens[0];
    let mut saved_frame=Position{display:area.uuid.clone(),normal:Rect{x:60,y:41,width:995,height:720},
        border:[0,28],maximized:false};
    let before=saved_frame.clone();
    for _ in 0..32{
        let bounds=saved(Main,&saved_frame,&screens).normal;
        saved_frame=current(Main,&saved_frame,area,Rect{height:bounds.height+28,..bounds},[bounds.width,bounds.height],false);
        let max=current(Main,&saved_frame,area,area.work,[1490,872],true);
        assert!(max.maximized);
        assert_eq!(saved(Main,&max,&screens).normal,bounds);
        saved_frame=current(Main,&max,area,Rect{height:bounds.height+28,..bounds},[bounds.width,bounds.height],false);
    }
    assert_eq!(before,saved_frame);
    assert_eq!(current(Main,&before,area,Rect::default(),[0,0],false),before);
}

#[test]
fn invalid_or_absent_legacy_values_and_tiny_displays_always_leave_visible_bounds(){
    let tiny=Rect{x:-491,y:40,width:480,height:280};
    let screen=Screen{id:DisplayId::new(7),uuid:"small".into(),work:tiny,desktop:tiny};
    for raw in [Value::Null,json!({"x":"NaN","y":99,"width":-100,"height":0}),
        json!({"x":-1e200,"y":1e300,"width":1e100,"height":1e200}),
        json!({"x":null,"y":null,"width":1400,"height":910})]{
        let open=legacy(Main,&raw,std::slice::from_ref(&screen));
        assert_eq!((open.normal.x,open.normal.y),(tiny.x,tiny.y));
        assert!(open.minimum[0]<=tiny.width && open.minimum[1]<=tiny.height);
        assert!(open.normal.width<=tiny.width && open.normal.height<=tiny.height);
    }
}

#[test]
fn missing_window_coordinates_center_and_legacy_changes_do_not_override_local_choices(){
    let views=screens();
    let mut state=Positions::default();
    state.fill(&json!({"x":null,"y":null}),&views);
    let v=saved(Main,state.0[0].as_ref().unwrap(),&views);
    assert!(v.normal.x>views[0].work.x && v.normal.y>views[0].work.y);
    let bytes=serde_json::to_vec(&state).unwrap();
    let mut next:Positions=serde_json::from_slice(&bytes).unwrap();
    next.fill(&json!({"x":0,"y":0,"is_maximized":true}),&views);
    assert_eq!(next,state);
}
