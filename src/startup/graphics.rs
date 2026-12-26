//! Choose the renderer once, before GPUI creates any windows or devices.
use std::sync::OnceLock;

static ACCELERATED:OnceLock<bool>=OnceLock::new();

pub(super) fn configure(enabled:bool,automated:bool) {
    let force_cpu=cfg!(feature="visual-checks") && automated
        && std::env::var_os("BM_QA_CPU").as_deref()==Some(std::ffi::OsStr::new("1"));
    let enabled=*ACCELERATED.get_or_init(||enabled && !force_cpu);
    #[cfg(target_os="macos")]
    gpui_platform_apple::set_software_rendering(!enabled);
    #[cfg(windows)]
    gpui_renderer_d3d11::set_software_rendering(!enabled);
}

pub(crate) fn using_cpu()->bool {
    #[cfg(target_os="macos")]
    {gpui_platform_apple::software_rendering()}
    #[cfg(windows)]
    {gpui_renderer_d3d11::software_rendering()}
    #[cfg(not(any(target_os="macos",windows)))]
    {false}
}

pub(crate) fn restart(saved:bool)->bool {
    saved!=ACCELERATED.get().copied().unwrap_or(true)
}

pub(crate) fn caption(saved:bool,draft:bool)->&'static str {
    let cpu=using_cpu();
    if cpu && ACCELERATED.get()==Some(&true) {
        return match (saved,draft) {
            (true,true)=>"GPU를 사용할 수 없어 이번에는 CPU로 표시합니다.",
            (false,false)=>"현재 CPU로 표시 중입니다. 다음 실행에도 CPU를 사용합니다.",
            (_,true)=>"적용하고 다시 시작하면 GPU 사용을 다시 시도합니다.",
            (_,false)=>"적용하면 다음 실행에도 CPU를 사용합니다.",
        };
    }
    description(cpu,restart(saved),saved!=draft)
}

fn description(cpu:bool,pending:bool,edited:bool)->&'static str {
    match (cpu,pending,edited) {
        (_,true,true)=>"적용하면 현재 실행 중인 설정으로 돌아갑니다.",
        (_,false,true)=>"적용한 뒤 앱을 다시 시작하면 변경됩니다.",
        (true,true,false)=>"현재 CPU로 표시 중입니다. 다시 시작하면 GPU를 사용합니다.",
        (false,true,false)=>"현재 GPU로 표시 중입니다. 다시 시작하면 CPU를 사용합니다.",
        (true,false,false)=>"현재 CPU로 표시 중입니다. 변경 시 다시 시작해야 합니다.",
        (false,false,false)=>"현재 GPU로 표시 중입니다. 변경 시 다시 시작해야 합니다.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_notice_distinguishes_unsaved_pending_and_reverted_values() {
        for cpu in [false,true] {
            let current=description(cpu,false,false);
            assert!(current.contains(if cpu {"CPU"}else{"GPU"}));
            let pending=description(cpu,true,false);
            assert!(pending.contains("CPU") && pending.contains("GPU"));
            assert_ne!(pending,current);
            assert!(description(cpu,true,true).contains("돌아갑니다"));
            assert!(description(cpu,false,true).contains("적용한 뒤"));
        }
    }
}
