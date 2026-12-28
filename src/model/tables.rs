//! The large tables of a model, read once for all the sessions that use it. Without this each session keeps its own, and
//! while the models worked this program took twice the memory.

use ort::value::{DynValue, Tensor};
use std::sync::Arc;

/// In bytes. Smaller ones are not worth it.
const LARGE: usize = 10_000;

/// The tables of an ONNX file, with their names. The file is a protobuf message with a graph in field 7, which has the tables
/// in field 5. One that cannot be read here is left out: then each session reads its own, and says what is wrong.
pub fn of(model: &[u8]) -> Vec<(String, Arc<DynValue>)> {
    let graph = fields(model).find(|(field, ..)| *field == 7).map_or(&[][..], |(.., graph)| graph);
    fields(graph).filter(|(field, ..)| *field == 5).filter_map(|(.., table)| read(table)).collect()
}

fn read(table: &[u8]) -> Option<(String, Arc<DynValue>)> {
    let (mut shape, mut kind, mut name, mut data) = (vec![], 0, "", &[][..]);
    for (field, number, bytes) in fields(table) {
        match field {
            1 => shape.push(number as usize),
            2 => kind = number,
            8 => name = std::str::from_utf8(bytes).ok()?,
            9 => data = bytes,
            _ => {}
        }
    }
    if data.len() < LARGE {
        return None;
    }
    let value = match kind {
        1 => {
            let numbers = data.as_chunks().0.iter().map(|bytes| f32::from_le_bytes(*bytes));
            Tensor::from_array((shape, numbers.collect::<Vec<_>>())).ok()?.into_dyn()
        }
        2 => Tensor::from_array((shape, data.to_vec())).ok()?.into_dyn(),
        3 => Tensor::from_array((shape, data.iter().map(|byte| *byte as i8).collect::<Vec<_>>())).ok()?.into_dyn(),
        _ => return None,
    };
    Some((name.into(), Arc::new(value)))
}

/// The fields of a protobuf message: which one, and its number or its bytes. Ends early where the message is damaged.
fn fields(mut data: &[u8]) -> impl Iterator<Item = (u64, u64, &[u8])> {
    std::iter::from_fn(move || {
        let key = number(&mut data)?;
        let (value, length) = match key & 7 {
            0 => (number(&mut data)?, 0),
            1 => (0, 8),
            2 => (0, number(&mut data)?),
            5 => (0, 4),
            _ => return None,
        };
        let (bytes, rest) = data.split_at_checked(length as usize)?;
        data = rest;
        Some((key >> 3, value, bytes))
    })
}

fn number(data: &mut &[u8]) -> Option<u64> {
    let mut number = 0;
    for shift in (0..64).step_by(7) {
        let (byte, rest) = data.split_first()?;
        *data = rest;
        number |= u64::from(byte & 127) << shift;
        if *byte < 128 {
            return Some(number);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(number: u8, bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![number << 3 | 2];
        let mut length = bytes.len();
        while length > 127 {
            out.push(length as u8 | 128);
            length >>= 7;
        }
        out.push(length as u8);
        [&out, bytes].concat()
    }

    #[test]
    fn large_tables_are_found_and_damage_is_left_to_the_session() {
        let table = |kind: u8, name: &str, data: &[u8]| {
            let shape = [&[8, 128 | 100, 1][..], &[8, 64], &[16, kind]].concat();
            field(5, &[shape, field(8, name.as_bytes()), field(9, data)].concat())
        };
        let ones = 1f32.to_le_bytes().repeat(228 * 64);
        let graph =
            [table(1, "floats", &ones), table(3, "bytes", &[255; 228 * 64]), table(1, "small", &[0; 8])].concat();
        // Its version comes before the graph.
        let model = [vec![8, 9], field(7, &graph)].concat();
        let found = of(&model);
        assert_eq!(found.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["floats", "bytes"]);
        let (shape, numbers) = found[0].1.try_extract_tensor::<f32>().unwrap();
        assert_eq!((&shape[..], numbers[0], numbers.len()), (&[228, 64][..], 1.0, 228 * 64));
        assert_eq!(found[1].1.try_extract_tensor::<i8>().unwrap().1[0], -1);
        for end in [0, 1, 5, 60, graph.len() / 2] {
            assert!(of(&model[..end]).len() < 2, "{end}");
        }
        // The shape does not fit.
        assert!(of(&field(7, &table(1, "wrong", &ones[4..]))).is_empty());
    }
}
