# Where the time of JSON goes

`bench/json_parts.kin`, built with Kinetica 0.10.1, best of 7 runs in one program.

| values | MB | read ms | write ms |
|---|---:|---:|---:|
| things (id, name, 3 numbers) | 4.1 | 31.4 | 12.1 |
| 400,000 whole numbers | 2.8 | 22.8 | 9.6 |
| 400,000 numbers with a point | 4.0 | 32.5 | 24.5 |
| 400,000 short texts | 5.5 | 15.7 | 11.0 |
| 400,000 texts with a backslash | 6.3 | 39.5 | 18.6 |

- **Reading is the slow half**: 31 of 43 ms for the things.
- **The table takes more than half of reading**: 18 of 31 ms (`json.get` of the first field, which
  makes the same table and then stops). `read_value` in `library/json.kin` writes a row of 32 bytes
  for every value and every name: about 9 rows for each thing, 24 MB for a text of 4 MB.
- The other 13 ms compare the table with the type (`check_row`) and make the values (`make_row`);
  they were not measured apart.

## Since then

`library/quick.kin` reads a text that looks as wanted in one pass, without a table; all others take
the way described above, which tells what is wrong. Reading the things takes about 6 ms instead of
31, writing them about 5.5 instead of 12. 72,000 random texts gave the same values and the same
errors as 0.10.0.

## What to try, not measured yet

1. Rows of 16 bytes: where a value starts and ends fits in 4 bytes each for texts below 4 GB.
2. One pass over the letters of a number: `read_value` looks for its end, `good_number` goes over
   it again, and `whole_number` does so twice more, once to check and once to make the value.
3. Names of fields that come in the order of the type need no search in `row_named`.

## The comparison with C++ and Rust in `suite.py`

It is not a fair one: those readers are written for this one text. They find no
mistakes, know no `\` in texts, no numbers below zero and no other fields. `json.read` checks
everything and makes nothing when the text does not fit. A real library would be the right thing to compare with.
