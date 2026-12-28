use super::*;

impl Desk {
    pub(crate) fn setup_probe(&self)->serde_json::Value{
        let setup = self.setup_draft();
        let (draft,error) = setup.unwrap_or_default();
        serde_json::json!({
            "dashboard":self.browser.route==Route::Dashboard,"guided":setup.is_some(),
            "draft":draft,"error":error,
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
                self.unregister_library(self.lib.roots[0],w,cx);
            }
            "guide"|"reopen"|"options"=>self.open_library_settings(w,cx),
            "child-menu"=>{
                let path=books.join("onboard-test");
                let id=self.lib.roots.iter().copied().find(|&id|self.lib.folders[id].path==path).unwrap();
                self.root_actions(id,w,cx);
            }
            _=>self.exercise_first_library(op,books,w,cx),
        }
    }
}
