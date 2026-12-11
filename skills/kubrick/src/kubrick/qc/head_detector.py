"""Opt-in frontal human face box from a locally installed OpenCV cascade."""

from __future__ import annotations


class FrontalHeadDetector:
    name = "opencv-frontal/1"

    def __call__(self, image, character):
        try:
            from pathlib import Path

            import cv2
            import numpy as np
        except ImportError:
            return None
        if not hasattr(cv2, "CascadeClassifier") or not getattr(cv2.data, "haarcascades", None):
            return None
        cascade = cv2.CascadeClassifier(
            str(Path(cv2.data.haarcascades) / "haarcascade_frontalface_default.xml")
        )
        if cascade.empty():
            return None
        pixels = np.frombuffer(image.pixels, dtype=np.uint8).reshape(image.height, image.width, 3)
        faces = cascade.detectMultiScale(cv2.cvtColor(pixels, cv2.COLOR_RGB2GRAY))
        if len(faces) != 1:
            return None
        x, y, w, h = map(int, faces[0])
        return (x / image.width, y / image.height, (x + w) / image.width, (y + h) / image.height)
