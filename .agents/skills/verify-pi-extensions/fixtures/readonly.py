try:
    write_text("should-not-exist.txt", "written by a read-only cell")
    print("MARKER readonly: NOT REFUSED")
except PermissionError as error:
    print("MARKER readonly: refused:", error)
