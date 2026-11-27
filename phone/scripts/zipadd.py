#!/usr/bin/env python3
"""zipadd.py <zip> <base dir> <stored|deflated> <file relative to base>...  (stand-in for `zip -X`, which is not everywhere)"""
import sys, zipfile, os
z, base, mode, *files = sys.argv[1:]
with zipfile.ZipFile(z, "a") as f:
    for name in files:
        f.write(os.path.join(base, name), name, zipfile.ZIP_STORED if mode == "stored" else zipfile.ZIP_DEFLATED)
