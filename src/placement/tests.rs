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
    assert_eq!(main.normal,Rect{x:82,y:60,width:1280,height:720});
    assert_eq!(main.target,displays[0].id);
    assert_eq!(reader.normal,Rect{x:110,y:200,width:1100,height:815});
    assert_eq!(reader.target,displays[1].id);
    assert_eq!(audio.normal,Rect{x:110,y:145,width:820,height:650});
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
    assert_eq!(restored.normal,Rect{x:1400,y:10,width:1280,height:720});
    assert!(restored.maximized);
    let home=saved(Main,&old,&[a]);
    let y = if cfg!(any(target_os = "macos", windows)) { 104 } else { 106 };
    assert_eq!(home.normal,Rect{x:115,y,width:1280,height:720});
    assert!(home.maximized);
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn old_native_frames_leave_room_for_one_custom_caption_at_the_bottom_edge() {
    let views = screens();
    let area = &views[0];
    let caption = crate::titlebar::HEIGHT as i32;
    for frame in [0, 28, caption, caption + 8] {
        let old = Position {
            display: area.uuid.clone(), normal: Rect { x: 50, y: 180, width: 1280, height: 720 },
            border: [0, frame], maximized: false,
        };
        let restored = saved(Main, &old, &views).normal;
        assert_eq!(restored.height, 720);
        assert_eq!(restored.y + restored.height + frame.max(caption), area.work.y + area.work.height);
    }
}

#[test]
fn repeated_open_measure_save_does_not_accumulate_titlebar_pixels_or_replace_unzoomed_bounds(){
    let screens=screens();
    let area=&screens[0];
    let mut saved_frame=Position{display:area.uuid.clone(),normal:Rect{x:60,y:41,width:1335,height:720},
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
fn reader_and_audiobook_clamp_old_sizes_by_axis() {
    let displays = screens();
    for role in [Reader, Audio] {
        for (width, height, expected) in [(720, 480, [820, 560]), (750, 685, [820, 685]), (930, 512, [930, 560])] {
            let normal = Rect { width, height, ..Rect::default() };
            let state = Position {
                display: displays[0].uuid.clone(), normal, border: [0, 32], maximized: false,
            };
            let open = saved(role, &state, &displays);
            assert_eq!(open.minimum, [820, 560]);
            assert_eq!([open.normal.width, open.normal.height], expected);
        }
    }
}

#[test]
fn a_tiny_display_keeps_the_workspace_origin_reachable_and_fits_auxiliary_windows(){
    let tiny=Rect{x:-491,y:40,width:480,height:280};
    let screen=Screen{id:DisplayId::new(7),uuid:"small".into(),work:tiny,desktop:tiny};
    for raw in [Value::Null,json!({"x":"NaN","y":99,"width":-100,"height":0}),
        json!({"x":-1e200,"y":1e300,"width":1e100,"height":1e200}),
        json!({"x":null,"y":null,"width":1400,"height":910})]{
        let open=legacy(Main,&raw,std::slice::from_ref(&screen));
        assert_eq!((open.normal.x,open.normal.y),(tiny.x,tiny.y));
        assert_eq!(open.minimum, [1280, 720]);
        assert_eq!([open.normal.width, open.normal.height], open.minimum);
        for role in [Reader, Audio] {
            let viewer = legacy(role, &raw, std::slice::from_ref(&screen));
            assert!(viewer.minimum[0] <= tiny.width && viewer.minimum[1] <= tiny.height);
            assert!(viewer.normal.width <= tiny.width && viewer.normal.height <= tiny.height);
        }
    }
}

#[test]
fn main_size_limits_apply_per_axis_on_first_launch_import_restore_and_capture() {
    let views = screens();
    let area = &views[0];
    let first = legacy(Main, &Value::Null, &views);
    assert_eq!([first.normal.width, first.normal.height], [1280, 800]);
    for (requested, expected) in [
        ([790, 570], [1280, 720]), ([790, 820], [1280, 820]),
        ([1390, 570], [1390, 720]), ([1390, 820], [1390, 820]),
    ] {
        let [width, height] = requested;
        let imported = legacy(Main, &json!({"width": width, "height": height}), &views);
        let rect = Rect { x: 10, y: 30, width, height };
        let old = Position { display: area.uuid.clone(), normal: rect, border: [0, 28], maximized: false };
        let captured = current(Main, &old, area, Rect { height: height + 28, ..rect }, requested, false);
        for frame in [imported, saved(Main, &old, &views), saved(Main, &captured, &views)] {
            assert_eq!(frame.minimum, [1280, 720]);
            assert_eq!([frame.normal.width, frame.normal.height], expected);
        }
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
