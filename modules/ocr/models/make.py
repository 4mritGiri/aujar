"""Makes the three models of this folder from those of PaddleOCR.

    python make.py FOLDER

FOLDER has the six files of `FROM`, from https://huggingface.co/PaddlePaddle/<name>/resolve/<version>/<file>.
Needs onnx 1.24, onnxruntime 1.32 and PyYAML.
"""

import hashlib
import pathlib
import sys

import onnx
import yaml
from onnx import numpy_helper
from onnxruntime.quantization import QuantType, quantize_dynamic

FROM = {
    "det_small": ("PP-OCRv6_small_det_onnx", "28fe5895c24fd108c19eb3e8479f4ab385fbfc62",
                  "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e"),
    "rec_tiny": ("PP-OCRv6_tiny_rec_onnx", "2612ab37152ae0a677521bae4e1e3d4fb4cf7c30",
                 "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6"),
    "rec_small": ("PP-OCRv6_small_rec_onnx", "b8f84f0b80c529de40b4fbb3544b84fa7233a513",
                  "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634"),
}
HERE = pathlib.Path(__file__).parent


def model(folder, name):
    """`<name>.onnx` is its `inference.onnx`."""
    data = (folder / f"{name}.onnx").read_bytes()

    if hashlib.sha256(data).hexdigest() != FROM[name][2]:
        sys.exit(f"{name}.onnx is not the one that is meant")

    return onnx.load_from_string(data)


def is_kept(letter):
    """Latin, Greek and Cyrillic letters, digits and signs. Not Chinese and Japanese, which are most of it."""
    code = ord(letter[0])

    return code < 0x2E80 and not 0x900 <= code < 0x1E00


def fewer_letters(made, folder, name):
    """Only the letters that are kept. `<name>.yml` is its `inference.yml`."""
    config = yaml.safe_load((folder / f"{name}.yml").read_text(encoding="utf-8"))
    letters = [str(letter) for letter in config["PostProcess"]["character_dict"]]
    many = len(letters) + 2
    # The first says that there is no letter, the last is a space.
    keep = [0, *(at + 1 for at, letter in enumerate(letters) if is_kept(letter)), many - 1]

    for at, part in enumerate(made.graph.initializer):
        if part.dims and part.dims[-1] == many:
            less = numpy_helper.to_array(part)[..., keep].copy()
            made.graph.initializer[at].CopyFrom(numpy_helper.from_array(less, part.name))

    size = made.graph.output[0].type.tensor_type.shape.dim[-1]
    size.ClearField("dim_param")
    size.dim_value = len(keep)
    del made.graph.value_info[:]

    return made, "\n".join(letters[at - 1] for at in keep[1:-1])


def in_bytes(made, to, **more):
    """Weights of one byte instead of four."""
    quantize_dynamic(onnx.shape_inference.infer_shapes(made), to, weight_type=QuantType.QInt8,
                     op_types_to_quantize=["MatMul", "Conv"], extra_options={"DisableShapeInference": True}, **more)


def fine_steps(made):
    """What goes over one channel alone, and small steps: in bytes they lose what tells letters apart."""
    sizes = {part.name: list(part.dims) for part in made.graph.initializer}

    for node in made.graph.node:
        if node.op_type == "Conv":
            group = next((given.i for given in node.attribute if given.name == "group"), 1)
            size = sizes.get(node.input[1], [1 << 20, 1])

            if group > 1 or size[0] * size[1] < 20_000:
                yield node.name


def main():
    folder = pathlib.Path(sys.argv[1])

    in_bytes(model(folder, "det_small"), HERE / "find.onnx")

    quick, letters = fewer_letters(model(folder, "rec_tiny"), folder, "rec_tiny")
    onnx.save(quick, HERE / "quick.onnx")
    (HERE / "quick.txt").write_text(letters, encoding="utf-8")

    sure, letters = fewer_letters(model(folder, "rec_small"), folder, "rec_small")
    in_bytes(sure, HERE / "sure.onnx", per_channel=True, nodes_to_exclude=list(fine_steps(sure)))
    (HERE / "sure.txt").write_text(letters, encoding="utf-8")


main()
