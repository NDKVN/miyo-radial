import logging
import multiprocessing
import os
import sys
import warnings

warnings.filterwarnings("ignore")
logging.disable(logging.INFO)

from pdf2docx import Converter


def main():
    if len(sys.argv) < 3:
        sys.stderr.write("Usage: pdf_to_word.py <input.pdf> <output.docx>\n")
        sys.exit(2)

    pdf_path = sys.argv[1]
    docx_path = sys.argv[2]
    file_size = os.path.getsize(pdf_path)

    cv = Converter(pdf_path)
    try:
        page_count = len(cv.fitz_doc)
        use_mp = (page_count >= 12) or (file_size >= 2 * 1024 * 1024 and page_count >= 6)
        if use_mp:
            max_workers = min(6, max(2, (os.cpu_count() or 4) // 2))
            workers = min(max(2, page_count // 3), max_workers)
            cv.convert(docx_path, start=0, end=None, multi_processing=True, cpu_count=workers)
        else:
            cv.convert(docx_path, start=0, end=None, multi_processing=False)
    finally:
        cv.close()


if __name__ == "__main__":
    multiprocessing.freeze_support()
    main()
