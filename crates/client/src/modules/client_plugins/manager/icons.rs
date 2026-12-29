use assets::image::decode_png_premultiplied;
use plugin_host::picture_size;

use crate::additions::PLUGINS_ICON;
use crate::engine::assets::{AssetStore, Decoded};
use crate::modules::client_plugins::images::{ICON_SIDE, grown};

#[derive(Debug, Default)]
pub struct Icons {
    kept: Vec<Icon>,
}

#[derive(Debug)]
struct Icon {
    id: String,
    asset: Option<String>,
}

impl Icons {
    pub fn of(&self, id: &str) -> &str {
        self.kept.iter().find(|icon| icon.id == id).and_then(|icon| icon.asset.as_deref()).unwrap_or(PLUGINS_ICON)
    }

    pub fn show(&mut self, assets: &mut AssetStore, id: &str, png: Option<&[u8]>) {
        self.forget(assets, id);
        let image = png
            .filter(|png| picture_size(png).is_ok())
            .and_then(|png| decode_png_premultiplied(png).ok())
            .and_then(|image| grown(&image, ICON_SIDE));
        let asset = image.map(|image| {
            let asset = format!("plugin_icon/{id}");
            assets.keep(&asset, Decoded::Image(image));
            asset
        });
        self.kept.push(Icon { id: id.into(), asset });
    }

    pub fn forget(&mut self, assets: &mut AssetStore, id: &str) {
        for icon in self.kept.extract_if(.., |icon| icon.id == id) {
            if let Some(asset) = icon.asset {
                assets.release(&asset);
            }
        }
    }
}
