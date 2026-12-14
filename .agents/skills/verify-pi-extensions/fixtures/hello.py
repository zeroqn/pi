print('MARKER hello', 2 + 2)
print((await bash('echo MARKER-bash'))['stdout'].strip())
