# The models that read words

The first three are made by [`make.py`](make.py) from PP-OCRv6 of [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR)
(© PaddlePaddle Authors, [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0), the same license as Aujar), and
changed: only Latin, Greek and Cyrillic letters, digits and signs are left, and most weights of `find` and `sure` take one
byte instead of four.

| File         | Made from            | Size   | What it does                                       |
| ------------ | -------------------- | ------ | -------------------------------------------------- |
| `find.onnx`  | `PP-OCRv6_small_det` | 2.6 MB | Finds the lines of writing in a picture            |
| `quick.onnx` | `PP-OCRv6_tiny_rec`  | 2.4 MB | Reads every line                                   |
| `sure.onnx`  | `PP-OCRv6_small_rec` | 4.2 MB | Reads again the lines `quick` is not sure of       |
| `numerals.onnx` | our own           | 0.2 MB | Reads numbers in digits of Devanagari              |

[`numerals.py`](numerals.py) makes `numerals.onnx`: it learned from numbers drawn with fonts of Linux, blurred and bent
like photos. No photos and no papers of anybody were used.

`quick.txt`, `sure.txt` and `numerals.txt` are the letters they know, one in each line.

How many of the 145 numbers in photos of three pages of a printed report were read with every digit right:

| Photos                          | Tesseract | These |
| ------------------------------- | --------- | ----- |
| Good                            | 142       | 145   |
| Of a middling camera            | 131       | 145   |
| Blurred, dark and with grain    | 6         | 119   |

On a photo of a page in Nepali with 33 numbers, Tesseract had 14 right and `numerals` all 33. Nepali words are read by
Tesseract.
