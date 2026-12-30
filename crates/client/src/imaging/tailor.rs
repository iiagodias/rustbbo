use avatar::kind;
use avatar::kind::PartKind;
use render::Garment;

const CLOTHES: [PartKind; 13] = [
    kind!("ch"),
    kind!("cc"),
    kind!("cp"),
    kind!("ca"),
    kind!("ls"),
    kind!("rs"),
    kind!("lc"),
    kind!("rc"),
    kind!("lg"),
    kind!("sh"),
    kind!("wa"),
    kind!("ha"),
    kind!("he"),
];

fn garment(kind: PartKind) -> PartKind {
    if kind == kind!("cp") { kind!("ch") } else { kind }
}

#[derive(Default)]
pub struct Tailor {
    order: u8,
    last: Option<PartKind>,
}

impl Tailor {
    pub fn next(&mut self, kind: PartKind) -> Garment {
        let worn = garment(kind);
        if self.last.replace(worn) != Some(worn) {
            self.order = self.order.saturating_add(1);
        }
        Garment { order: self.order, is_cloth: CLOTHES.contains(&kind) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_print_belongs_to_its_shirt_and_only_clothes_are_cloth() {
        let mut tailor = Tailor::default();
        let worn = [kind!("bd"), kind!("ch"), kind!("cp"), kind!("ch"), kind!("hd"), kind!("ha")].map(|kind| tailor.next(kind));
        let cloth = |order| Garment { order, is_cloth: true };
        let skin = |order| Garment { order, is_cloth: false };
        assert_eq!(worn, [skin(1), cloth(2), cloth(2), cloth(2), skin(3), cloth(4)]);
    }
}
