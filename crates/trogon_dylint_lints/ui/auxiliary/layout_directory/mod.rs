mod parser;

fn private_value() -> u8 {
    parser::value()
}

#[cfg(test)]
mod tests;
