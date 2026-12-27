#!/usr/bin/env python3
"""Makes numerals.onnx, which reads numbers in Devanagari digits: a small network that learns from pictures
drawn with the fonts of this computer. Needs torch, numpy, pillow (with raqm) and onnx.

    python3 numerals.py learn numerals.pt [minutes]
    python3 numerals.py write numerals.pt numerals.onnx numerals.txt
"""

import glob
import os
import random
import sys
import time

import numpy as np
import torch
from PIL import Image, ImageDraw, ImageFilter, ImageFont
from torch import nn

HIGH = 48
DIGITS = "०१२३४५६७८९"
# The stroke is in many papers what is between rupees and paisa.
SIGNS = ",.()-%/।"
# Any other letter: a number that has one is none.
OTHER = "?"
LETTERS = DIGITS + SIGNS + OTHER
NONE, SPACE = 0, len(LETTERS) + 1
FONTS = "/usr/share/fonts/truetype"
# Those that reports and letters are printed in come more often.
DEVANAGARI = {
    "fonts-deva-extra/kalimati.ttf": 5, "fonts-deva-extra/samanata.ttf": 2, "lohit-devanagari/Lohit-Devanagari.ttf": 2,
    "noto/NotoSansDevanagari-Regular.ttf": 2, "noto/NotoSansDevanagari-Bold.ttf": 1, "noto/NotoSerifDevanagari-Regular.ttf": 1,
    "noto/NotoSerifDevanagari-Bold.ttf": 1, "annapurna/AnnapurnaSIL-Regular.ttf": 1, "annapurna/AnnapurnaSIL-Bold.ttf": 1,
    "fonts-deva-extra/chandas1-2.ttf": 1, "Gargi/Gargi.ttf": 2, "Nakula/nakula.ttf": 2, "Sahadeva/sahadeva.ttf": 1,
    "Sarai/Sarai.ttf": 1,
}
LATIN = glob.glob(f"{FONTS}/dejavu/*.ttf") + glob.glob(f"{FONTS}/liberation*/*.ttf") + glob.glob(f"{FONTS}/noto/NotoSans-*.ttf")
CONSONANTS = "कखगघचछजझटठडढणतथदधनपफबभमयरलवशषसह"
SIGNS_OVER = ["", "", "", "ा", "ि", "ी", "ु", "ू", "े", "ै", "ो", "ौ", "ं", "्"]


def grouped(digits):
    """With commas, as most of the world and as South Asia writes them."""
    if random.random() < 0.65:
        parts, step = [], 3
    else:
        parts, step = [digits[-3:]], 2
        digits = digits[:-3]
    while digits:
        parts.insert(0, digits[-step:])
        digits = digits[:-step]
    return ",".join(parts)


def number(digits=DIGITS):
    long = random.choice([1, 2, 2, 3, 4, 5, 6, 7, 8, 9, 9, 10, 10, 11])
    text = "".join(random.choice(digits) for _ in range(long))
    kind = random.random()
    if kind < 0.65:
        text = grouped(text)
    elif kind < 0.75:
        text = f"{text[:4]}/{text[4:6] or random.choice(digits)}"
    if random.random() < 0.15:
        text += random.choice("..।" if digits == DIGITS else ".") + "".join(random.choice(digits) for _ in range(random.choice([1, 2, 2])))
    kind = random.random()
    if kind < 0.12:
        text = f"({text})"
    elif kind < 0.17:
        text += "%"
    elif kind < 0.22:
        text = "-" + text
    elif kind < 0.25:
        text += "."
    elif kind < 0.28 and digits == DIGITS:
        text += random.choice(["।", "।-"])
    return text


def word():
    """Letters of Devanagari, and one sign for each that takes room of its own."""
    parts = [random.choice(CONSONANTS) + random.choice(SIGNS_OVER) for _ in range(random.randint(1, 7))]
    text = "".join(parts).rstrip("्")
    return text, OTHER * max(1, len(parts) - "".join(parts[:-1]).count("्"))


def latin():
    if random.random() < 0.6:
        text = number("0123456789")
        return text, "".join(OTHER if c.isdigit() else c for c in text)
    text = "".join(random.choice("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ") for _ in range(random.randint(1, 9)))
    return text, OTHER * len(text)


def line():
    """What is drawn, what is to be read, and whether it is in Latin letters."""
    kind = random.random()
    if kind < 0.7:
        text = number()
        return text, text, False
    if kind < 0.82:
        parts = [word() for _ in range(random.randint(1, 3))]
        return " ".join(p[0] for p in parts), " ".join(p[1] for p in parts), False
    if kind < 0.9:
        parts = [word(), (number(),) * 2]
        random.shuffle(parts)
        return " ".join(p[0] for p in parts), " ".join(p[1] for p in parts), False
    return *latin(), True


FACES = {}


def face(is_latin):
    if is_latin:
        name = random.choice(LATIN)
    else:
        name = f"{FONTS}/" + random.choices(list(DEVANAGARI), list(DEVANAGARI.values()))[0]
    if name not in FACES:
        FACES[name] = ImageFont.truetype(name, 64)
    return FACES[name]


def drawn(text, is_latin):
    """A line as a camera sees it: in some size, bent, soft, with grain and parts of the lines of a table."""
    font = face(is_latin)
    stroke = random.choice([0, 0, 0, 1, 1, 2])
    image = Image.new("L", (int(font.getlength(text) * 1.5) + 240, 260), 0)
    draw = ImageDraw.Draw(image)
    apart = random.choice([0, 0, random.uniform(-3, 9)])
    if apart and all(c in DIGITS + SIGNS + "0123456789" for c in text):
        x = 90.0
        for c in text:
            draw.text((x, 80), c, 255, font, stroke_width=stroke)
            x += font.getlength(c) + apart
    else:
        draw.text((90, 80), text, 255, font, stroke_width=stroke)
    # Turned and leaning a little.
    lean, turn = random.gauss(0, 0.05), random.gauss(0, 0.012)
    image = image.transform(image.size, Image.Transform.AFFINE,
                            (1, lean, -lean * 130, turn, 1, -turn * image.width / 2), Image.Resampling.BILINEAR)
    left, top, right, bottom = image.getbbox() or (90, 80, 150, 140)
    # The box around a line is as high as its highest letters, more or less.
    bottom, top = max(bottom, top + 40), min(top, bottom - 40)
    tall = bottom - top
    top -= tall * random.uniform(-0.02, 0.32)
    bottom += tall * random.uniform(-0.02, 0.32)
    left -= tall * random.uniform(0, 0.5)
    right += tall * random.uniform(0, 0.5)
    left, top = max(0, left), max(0, top)
    right, bottom = min(image.width, right), min(image.height, bottom)
    if random.random() < 0.35:
        draw = ImageDraw.Draw(image)
        thick = random.randint(2, 6)
        for side in random.sample(range(4), random.choice([1, 1, 2])):
            by = random.uniform(-2, 5)
            slope = random.uniform(-5, 5)
            x, y = (left + by, right - by)[side % 2], (top + by, bottom - by)[side % 2]
            if side < 2:
                draw.line((x + slope, 0, x - slope, 260), 255, thick)
            else:
                draw.line((0, y + slope, image.width, y - slope), 255, thick)
    # As many dots as the camera had for it.
    small = random.choice([random.uniform(13, 24), random.uniform(16, 48)])
    wide = max(4, round((right - left) / (bottom - top) * small * random.uniform(0.85, 1.18)))
    image = image.filter(ImageFilter.GaussianBlur(tall / small * random.uniform(0.2, 0.75)))
    image = image.resize((wide, round(small)), Image.Resampling.BOX, (left, top, right, bottom))
    dots = np.asarray(image, np.float32) / 255
    paper, ink = random.uniform(0.75, 1), random.uniform(0, 0.45)
    dots = paper - dots * (paper - ink)
    dots += np.random.normal(0, random.choice([0, 0.01, 0.04, 0.08]), dots.shape)
    # Paper that was made white, and ink that was made dark.
    if random.random() < 0.6:
        dots = (dots - ink) / (paper - ink) * random.uniform(1, 1.35) - random.uniform(0, 0.15)
    image = Image.fromarray((dots.clip(0, 1) * 255).astype(np.uint8))
    if random.random() < 0.3:
        image = image.filter(ImageFilter.UnsharpMask(1, random.randint(50, 200), 0))
    wide = max(16, -(-round(wide * HIGH / small) // 8) * 8)
    return np.asarray(image.resize((wide, HIGH), Image.Resampling.BILINEAR), np.float32) / 127.5 - 1


class Lines(torch.utils.data.IterableDataset):
    def __iter__(self):
        seed = torch.initial_seed() % 2**32
        random.seed(seed)
        np.random.seed(seed)
        while True:
            all_of = []
            while len(all_of) < 64:
                text, read, is_latin = line()
                dots = drawn(text, is_latin)
                if dots.shape[1] <= 720:
                    all_of.append((dots, [SPACE if c == " " else LETTERS.index(c) + 1 for c in read]))
            wide = max(dots.shape[1] for dots, _ in all_of)
            batch = np.ones((len(all_of), 1, HIGH, wide), np.float32)
            for at, (dots, _) in enumerate(all_of):
                batch[at, 0, :, : dots.shape[1]] = dots
            yield (torch.from_numpy(batch).expand(-1, 3, -1, -1), torch.tensor([dots.shape[1] // 4 for dots, _ in all_of]),
                   torch.tensor(sum((read for _, read in all_of), [])), torch.tensor([len(read) for _, read in all_of]))


def block(before, after, size, step, around):
    return nn.Sequential(nn.Conv2d(before, after, size, step, around, bias=False), nn.BatchNorm2d(after), nn.ReLU())


class Numerals(nn.Module):
    def __init__(self):
        super().__init__()
        self.see = nn.Sequential(
            block(3, 16, 3, 2, 1), block(16, 32, 3, 2, 1), block(32, 48, 3, (2, 1), 1), block(48, 64, 3, (2, 1), 1),
            block(64, 96, 3, 1, (0, 1)))
        self.beside = nn.ModuleList(block(96, 96, (1, 5), 1, (0, 2)) for _ in range(2))
        self.say = nn.Conv2d(96, len(LETTERS) + 2, 1)

    def forward(self, dots):
        seen = self.see(dots)
        for beside in self.beside:
            seen = seen + beside(seen)
        return self.say(seen).squeeze(2).transpose(1, 2)


def learn(path, minutes):
    torch.set_num_threads(4)
    batches = iter(torch.utils.data.DataLoader(Lines(), None, num_workers=3, prefetch_factor=8))
    model = Numerals()
    if os.path.exists(path):
        # It goes on learning.
        model.load_state_dict(torch.load(path, weights_only=True))
    print(sum(p.numel() for p in model.parameters()), "weights", flush=True)
    best = torch.optim.AdamW(model.parameters(), 2e-3, weight_decay=0.01)
    loss_of = nn.CTCLoss(zero_infinity=True)
    began, at, mean = time.time(), 0, None
    while (part := (time.time() - began) / 60 / minutes) < 1:
        for group in best.param_groups:
            group["lr"] = 3e-3 * min(1, (at + 1) / 200) * (0.5 + 0.5 * np.cos(np.pi * part)) + 1e-5
        dots, wide, read, long = next(batches)
        loss = loss_of(model(dots).log_softmax(2).transpose(0, 1), read, wide, long)
        best.zero_grad()
        loss.backward()
        nn.utils.clip_grad_norm_(model.parameters(), 5)
        best.step()
        mean = loss.item() if mean is None else mean * 0.98 + loss.item() * 0.02
        at += 1
        if at % 250 == 0:
            print(at, round(part, 2), round(mean, 4), flush=True)
            torch.save(model.state_dict(), path)
    torch.save(model.state_dict(), path)


def loaded(path):
    model = Numerals()
    model.load_state_dict(torch.load(path, weights_only=True))
    return model.eval()


def write(path, onnx_path, letters_path):
    import onnx
    from onnx import TensorProto, helper, numpy_helper

    model = loaded(path)
    nodes, weights = [], []

    def weight(name, value):
        """One byte for each, and how large the bytes of each row are."""
        if value.ndim < 2:
            weights.append(numpy_helper.from_array(value, name))
            return
        size = np.abs(value).max(axis=tuple(range(1, value.ndim))) / 127
        small = np.round(value / size.reshape(-1, *[1] * (value.ndim - 1))).astype(np.int8)
        weights.extend([numpy_helper.from_array(small, name + "_b"), numpy_helper.from_array(size.astype(np.float32), name + "_s"),
                        numpy_helper.from_array(np.zeros(len(size), np.int8), name + "_z")])
        nodes.append(helper.make_node("DequantizeLinear", [name + "_b", name + "_s", name + "_z"], [name], axis=0))

    def conv(name, layer, given, norm=None):
        value, bias = layer.weight.detach().numpy(), None if layer.bias is None else layer.bias.detach().numpy()
        if norm is not None:
            size = (norm.weight / (norm.running_var + norm.eps).sqrt()).detach().numpy()
            value = value * size.reshape(-1, 1, 1, 1)
            bias = norm.bias.detach().numpy() - norm.running_mean.numpy() * size
        weight(name + "_w", value)
        weight(name + "_o", bias)
        nodes.append(helper.make_node("Conv", [given, name + "_w", name + "_o"], [name], strides=list(layer.stride),
                                      pads=list(layer.padding) * 2, kernel_shape=list(layer.kernel_size)))
        return name

    def relu(name):
        nodes.append(helper.make_node("Relu", [name], [name + "_r"]))
        return name + "_r"

    now = "x"
    for at, layer in enumerate(model.see):
        now = relu(conv(f"see{at}", layer[0], now, layer[1]))
    for at, layer in enumerate(model.beside):
        more = relu(conv(f"beside{at}", layer[0], now, layer[1]))
        nodes.append(helper.make_node("Add", [now, more], [f"sum{at}"]))
        now = f"sum{at}"
    now = conv("say", model.say, now)
    weights.append(numpy_helper.from_array(np.array([2], np.int64), "two"))
    nodes += [helper.make_node("Squeeze", [now, "two"], ["flat"]), helper.make_node("Transpose", ["flat"], ["steps"], perm=[0, 2, 1]),
              helper.make_node("Softmax", ["steps"], ["y"], axis=2)]
    graph = helper.make_graph(nodes, "numerals", [helper.make_tensor_value_info("x", TensorProto.FLOAT, [1, 3, HIGH, "wide"])],
                              [helper.make_tensor_value_info("y", TensorProto.FLOAT, [1, "steps", len(LETTERS) + 2])], weights)
    made = helper.make_model(graph, opset_imports=[helper.make_opsetid("", 13)])
    made.ir_version = 8
    onnx.checker.check_model(made)
    onnx.save(made, onnx_path)
    with open(letters_path, "w", encoding="utf-8") as out:
        out.write("\n".join(LETTERS) + "\n")


if __name__ == "__main__":
    if sys.argv[1] == "learn":
        learn(sys.argv[2], float(sys.argv[3]) if len(sys.argv) > 3 else 15)
    else:
        write(*sys.argv[2:5])
