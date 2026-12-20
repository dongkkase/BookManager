use super::*;

pub(super) fn inspect()->Status {
    Status{disabled:Some("이 환경에서는 파일 연결을 지원하지 않습니다."),..Default::default()}
}
pub(super) fn apply(choices:&Selection)->Applied {Applied{failed:choices.clone(),..Default::default()}}
pub(super) fn settings()->bool {false}
