use super::*;

struct Track {
    row: Option<usize>,
    asset: String,
    title: String,
}

#[derive(Default)]
pub(super) struct Options {
    tracks: Vec<Track>,
}

impl Options {
    pub(super) fn clear(&mut self) {
        self.tracks.clear();
    }

    pub(super) fn collect(&mut self, s: &Session) {
        self.clear();
        let assets = &s.project().assets;
        for (index, row) in s.flow.rows.iter().enumerate().filter(|(_, r)| r.node.kind == "audio") {
            let node = &row.node;
            let id = node.attr("assetId");
            let name = if node.attr("title").is_empty() {
                s.project().asset(id).map_or(interface::tr("오디오"), |a| a.name.as_str())
            } else { node.attr("title") };
            self.tracks.push(Track { row: Some(index), asset: id.to_owned(),
                title: format!("{} · {}", name, interface::tr("범위로 이동")) });
        }
        self.tracks.extend(assets.iter().filter(|a| a.kind == "audio").map(|a|
            Track { row: None, asset: a.id.clone(), title: a.name.clone() }));
    }
}

impl Form {
    pub(in crate::work::tools::writer) fn count(&self, kind: bool) -> usize {
        if kind { 2 } else { self.options.tracks.len().max(1) }
    }

    pub(in crate::work::tools::writer) fn value(&self, kind: bool) -> usize {
        if kind { return usize::from(self.background); }
        self.options.tracks.iter().position(|e| e.row == self.source && e.asset == self.asset).unwrap_or(0)
    }

    pub(in crate::work::tools::writer) fn label(&self, kind: bool, i: usize) -> &str {
        if kind { interface::tr(if i == 0 { "효과음" } else { "배경음" }) }
        else { self.options.tracks.get(i).map_or_else(|| interface::tr("오디오를 선택하거나 가져오세요"), |t| &t.title) }
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn choose_track(&mut self, kind: bool, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let form = &mut self.studio_mut().media;
        if kind { form.background = i == 1; }
        else if let Some(track) = form.options.tracks.get(i) {
            let (row, id) = (track.row, track.asset.clone());
            self.pick_track(row, &id, w, cx);
        }
        cx.notify();
    }
}
