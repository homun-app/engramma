"""BGR adapters. No fixture labels or file names used in selection."""

import ctypes as c
from functools import lru_cache

import cv2
import numpy as np


@lru_cache
def sampler():
    warp = c.CDLL("./crop.dylib").warp
    warp.argtypes = [
        c.c_void_p,
        c.c_size_t,
        c.c_size_t,
        c.c_void_p,
        c.c_void_p,
        c.c_size_t,
        c.c_size_t,
        c.c_uint,
    ]
    warp.restype = c.c_bool
    return warp


def sample(img, box, w, h, mode):
    if not (0 < w <= 4096 and 0 < h <= 4096):
        raise ValueError((w, h))
    img = np.ascontiguousarray(img, np.uint8)
    box = np.ascontiguousarray(box, np.float64)
    assert img.ndim == 3 and img.shape[2] == 3 and box.shape == (4, 2)
    assert np.isfinite(box).all() and np.abs(box).max() <= 16384
    dst = np.empty((h, w, 3), np.uint8)
    if not sampler()(
        img.ctypes.data,
        img.shape[1],
        img.shape[0],
        box.ctypes.data,
        dst.ctypes.data,
        w,
        h,
        mode,
    ):
        raise ValueError(box)
    return dst


def crop(img, box, mode="crop"):
    edges = np.linalg.norm(box - np.roll(box, 1, axis=0), axis=1)
    quant = round if mode == "nearest" else int
    w, h = quant(max(edges[1::2])), quant(max(edges[::2]))
    out = sample(img, box, w, h, {"float": 1, "linear": 2, "white": 3}.get(mode, 0))
    return np.rot90(out) if h * 2 >= 3 * w else out


def resize(img, box, mode):
    h, w = img.shape[:2]
    width = (48 * w + h - 1) // h
    if mode == "resize":
        return sample(img, box, width, 48, 4)
    return cv2.resize(img, (width, 48))


def gaps(lines):
    """Two aligned full rows next to one with a single missing column."""
    rows = []
    for line in lines:
        rows.append(
            [
                word[1]
                for i, word in enumerate(line)
                if not i or word[1] - line[i - 1][3] > 0.04
            ]
        )
    missing = set()
    for i, row in enumerate(rows):
        if len(row) < 2:
            continue
        for step in (1, -1):
            if not 0 <= i + 2 * step < len(rows):
                continue
            a, b = rows[i + step], rows[i + 2 * step]
            if len(a) != len(row) + 1 or len(a) != len(b):
                continue
            if any(abs(x - y) >= 0.05 for x, y in zip(a, b)):
                continue
            holes = [x for x in a if all(abs(x - y) >= 0.05 for y in row)]
            if len(holes) == 1 and all(any(abs(x - y) < 0.05 for x in a) for y in row):
                missing.add((i, holes[0]))
    return sorted(missing)


def supplement(lines, tokens, second):
    holes = gaps(lines)
    if not holes:
        return None
    words = second()
    added = 0
    for i, x in holes:
        line = lines[i]
        options = [
            (w, score)
            for w, score in words
            if abs(w[1] - x) < 0.05
            and w[2] < line[0][4]
            and w[4] > line[0][2]
            and all(w[3] <= t[1] or w[1] >= t[3] for t in line)
        ]
        if len(options) == 1:
            word, score = options[0]
            line.append(word)
            line.sort(key=lambda t: t[1])
            tokens.append((word[0], score * 100, word[4] - word[2]))
            added += 1
    return added
