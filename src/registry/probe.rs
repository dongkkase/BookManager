use super::*;

impl Desk {
    pub(crate) fn setup_probe(&self)->serde_json::Value{
        serde_json::json!({
            "dashboard":self.browser.route==Route::Dashboard,"guided":self.registry.guided && self.menu==Menu::Registry,
            "draft":self.registry.draft.len(),"error":self.registry.error.is_some(),
            "folders":self.lib.roots.len(),"books":self.lib.books.len(),"linked":self.lib.shared.is_some(),
        })
    }

    pub(crate) fn exercise_setup(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.automated && runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false));
        let books=profile::root().parent().unwrap().join("books");
        assert!(books.is_dir() && !books.is_symlink());
        match op {
            "empty"=>{
                self.menu=Menu::None;
                self.go(Route::Dashboard,w,cx);
                assert_eq!(self.lib.registrations.len(),1);
                assert_eq!(self.lib.registrations[0].path,books);
                self.edit_libraries(None,true,w,cx);
                self.apply_registration(w,cx);
            }
            "guide"|"reopen"|"options"=>self.library_setup(w,cx),
            "attempt"=>self.registration_key("enter",false,false,true,w,cx),
            "cancel"=>self.registration_key("escape",false,false,false,w,cx),
            "add"=>self.add_registrations(vec![books],w,cx),
            "more"=>{
                assert_eq!(self.lib.registrations.len(),1);
                self.add_registrations(vec![books.join("onboard-test")],w,cx);
                self.apply_registration(w,cx);
            }
            "relabel"=>{
                assert_eq!(self.lib.registrations.len(),2);
                self.edit_libraries(None,false,w,cx);
                self.registry.fields[0].update(cx,|field,cx|field.set("별칭",w,cx));
                self.registry.fields[1].update(cx,|field,cx|field.set("그룹",w,cx));
                self.apply_registration(w,cx);
            }
            "drop-child"=>{
                assert_eq!(self.lib.registrations[1].path,books.join("onboard-test"));
                self.edit_libraries(Some(self.lib.roots[1]),true,w,cx);
                self.apply_registration(w,cx);
            }
            "duplicate"=>self.add_registrations(vec![books.clone(),books],w,cx),
            "remove"=>self.unregister(w,cx),
            "lost"=>self.add_registrations(vec![books.join("unavailable-setup-test")],w,cx),
            "save"|"fail"=>{
                assert!(self.registry.save.is_focused(w));
                self.registration_key("enter",false,false,false,w,cx);
                self.apply_registration(w,cx);
            }
            "cycle"=>{
                for _ in 0..3{self.registration_key("tab",false,false,false,w,cx);}
                assert!(self.registry.fields[1].focus_handle(cx).is_focused(w));
                self.registration_key("tab",false,true,false,w,cx);
                assert!(self.registry.fields[0].focus_handle(cx).is_focused(w));
                for _ in 0..3{self.registration_key("tab",false,false,false,w,cx);}
                assert!(self.registry.save.is_focused(w));
            }
            _=>panic!("unknown onboarding probe"),
        }
    }
}
