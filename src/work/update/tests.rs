use super::*;
use serde_json::json;

#[test]
fn stable_releases_use_numeric_versions_and_cannot_downgrade(){
    let version=Version::parse;
    assert!(version("v3.10")>version("3.9.100"));
    assert_eq!(version("BookManager v03.10.0"),version("3.10"));
    assert_eq!(version("3.9"),version("3.9.0"));
    assert_eq!(version("latest"),None);
    assert_eq!(version("999999999999999999.0"),None);
    assert_eq!(Version::current().to_string(),env!("CARGO_PKG_VERSION"));
    for row in [json!({"draft":true}),json!({"prerelease":true})]{
        assert!(Offer::read(&row,"v103.0","","1").is_none());
    }
    for tag in [env!("CARGO_PKG_VERSION"),"0.0.0","other"]{
        assert!(Offer::read(&json!({}),tag,"","Id").is_none());
    }
    assert!(Offer::read(&json!({}),"","v103.0","Id").is_some());
}

#[test]
fn package_requires_a_matched_signed_native_pair_and_exact_repository_tag(){
    let tag="v18.1";
    let p=Platform::Mac;
    let name=p.name().unwrap();
    let sig=format!("{name}.sig");
    let rows=json!([{"name":name,"size":1024,"digest":format!("sha256:{}","a".repeat(64)),"browser_download_url":format!("{ROOT}{tag}/{name}")},
        {"name":sig,"size":64,"browser_download_url":format!("{ROOT}{tag}/{sig}")}]);
    let package=Package::read(p,tag,&rows).unwrap();
    assert_eq!(package.name,name);
    assert_eq!(Package::read(Platform::Windows,tag,&rows),Err(Issue::Missing));
    assert_eq!(Package::read(p,"v18.2",&rows),Err(Issue::Address));
    for bad in ["BookManager-mac.zip","BookManager-win.zip","BookManager-native-mac.zip"] {
        let mut data=rows.clone();
        data[0]["name"]=json!(bad);
        assert_eq!(Package::read(p,tag,&data),Err(Issue::Missing));
    }
    for src in ["http://github.com/a","https://github.com.example.org/","https://u:p@github.com/a",
        &format!("{ROOT}bad/../{tag}/{name}"),&format!("{ROOT}{tag}/{name}?test=1")]{
        let mut data=rows.clone();
        data[0]["browser_download_url"]=json!(src);
        assert_eq!(Package::read(p,tag,&data),Err(Issue::Address));
    }
    let mut data=rows.clone();
    data[0]["digest"]=json!("invalid");
    assert_eq!(Package::read(p,tag,&data),Err(Issue::Signature));
    let mut data=rows.clone();
    data[0]["size"]=json!(format::MAX_ZIP+1);
    assert_eq!(Package::read(p,tag,&data),Err(Issue::Size));
    let mut data=rows.clone();
    data[1]["size"]=json!(63);
    assert_eq!(Package::read(p,tag,&data),Err(Issue::Size));
    let mut data=rows.clone();
    data.as_array_mut().unwrap().push(rows[0].clone());
    assert_eq!(Package::read(p,tag,&data),Err(Issue::Missing));
}

#[test]
fn each_error_explains_which_step_failed(){
    for error in [Issue::Unsupported,Issue::Development,Issue::Missing,Issue::Address,Issue::Target,Issue::Write,
        Issue::Network,Issue::Size,Issue::Signature,Issue::NoKey,Issue::Archive,Issue::Identity,Issue::Launch,Issue::Stale,Issue::Unsaved,Issue::Cancelled]{
        assert!(!error.message().is_empty());
        let line=serde_json::to_vec(&Err::<(),_>(error)).unwrap();
        assert_eq!(serde_json::from_slice::<Result<()>>(&line).unwrap(),Err(error));
    }
}
