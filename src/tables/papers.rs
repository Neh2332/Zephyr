use crate::re::Re;

pub static MONEY: Re = Re::new(r"^\(?-?[$€£¥]?\s*-?\(?(?:\d{1,3}(?:,\d{2,3})*,\d{3}|\d{1,3}(?: \d{3})+|\d+)(?:\.\d+)?\)?\s*%?-?$", "");
pub static TOTALS: Re = Re::new(r"\b(?:sub ?-?total|grand total|total|sum|amount due|balance due|balance)\b", "i");
pub static RISKY: Re = Re::new(r"[=\t\r]|[-+@].*[(|!]", "s");
pub static UNKEPT: Re = Re::new(r"[\x00-\x08\x0b\x0c\x0e-\x1f]", "");
pub static FORMULA: Re = Re::new(r#"=(?:SUM|AVERAGE|MIN|MAX|COUNT|COUNTA|ROUND|IF|SUMIF|COUNTIF|AVERAGEIF|VLOOKUP|XLOOKUP|INDEX|MATCH|IFERROR|TODAY|YEAR|MONTH|DAY|ABS|LEN|LEFT|RIGHT|MID|TRIM|UPPER|LOWER|CONCAT|TEXT|AND|OR|NOT|SUMPRODUCT|MEDIAN|STDEV|RANK|LARGE|SMALL|[A-Z]{1,3}\d+|[-+*/(),.:;<>=&%$ \d]|\"[^\"]*\")+"#, "i");
