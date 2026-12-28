use super::*;

const TEXTURE_SIZE_UNIFORM: &str = "uUITextureSize";

pub fn find_interface_paint(pe: &Pe) -> Result<u32, ScanError> {
    let names = [string_rvas(pe, TEXTURE_SIZE_UNIFORM)];
    let paint = one(item_icon::functions_naming(pe, &names)
        .into_iter()
        .flatten()
        .filter_map(|(begin, _)| chunk_root(pe, begin))
        .collect())?;
    one(callers(pe, paint)
        .filter_map(|caller| chunk_root(pe, caller.begin))
        .collect())?;
    Ok(paint)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{for_each_archived_build, found};
    use super::*;

    #[test]
    fn finds_interface_paint_in_archived_builds() {
        for_each_archived_build(|build, pe| {
            found("interface paint", build, find_interface_paint(pe));
        });
    }
}
