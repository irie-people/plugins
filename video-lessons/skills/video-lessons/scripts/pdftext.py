#!/usr/bin/env python3
"""pdftext.py PDF — print a PDF's text, page by page. It needs pypdf: run it
through pdftext.sh, which brings the pinned pypdf with uv."""
import sys

from pypdf import PdfReader

reader = PdfReader(sys.argv[1])
if reader.is_encrypted:
    try:
        reader.decrypt("")
    except Exception as e:  # pypdf needs an extra package for AES
        sys.exit(f"pdftext: the PDF is encrypted and won't open without a password: {e}")
print(f"{len(reader.pages)} pages")
for i, page in enumerate(reader.pages, 1):
    print(f"\n=== page {i} ===")
    try:
        print(page.extract_text() or "(no text on this page: a scan or a figure)")
    except Exception as e:  # one broken page shouldn't lose the others
        print(f"(this page's text couldn't be read: {e})")
