brief = ("This is the verifier's fixture brief. It carries no CELL marker, so the deterministic model "
         "answers it with DONE and nothing else.")
handle = await rlm.spawn(brief, name="verify-child")
print("MARKER child:", handle["child_id"], handle["status"], "depth", handle["depth"])
waited = await rlm.wait([handle["child_id"]], timeout=180)
child = waited[0]
print("MARKER answer:", repr(child["answer"]), "status", child["status"], "model", child["model"])
print("MARKER exact:", child["answer"] == "DONE")
