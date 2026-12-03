# The two exports a `bin/pi` wrapper carries on the one platform whose ONNX Runtime shim exists.
#
# Magic Context's local embeddings are native on a host that embeds a Bun >= 1.4: the plugin loads the
# binding `../packages/onnxruntime-node` ships, and glibc reads `LD_LIBRARY_PATH` before any JavaScript
# runs. So both exports belong in the *launching* environment of whatever starts pi, not in an extension.
#
# `LD_LIBRARY_PATH` names the shim's directory (the only place the binding's `NEEDED libonnxrtabi24.so.1`
# is satisfied) plus libstdc++/libgcc_s for its other needs; `ONNXRUNTIME_LIB_PATH` names the *real*
# library's directory, which the shim forwards to. `\'\'${LD_LIBRARY_PATH:+:…}` keeps an inherited search
# path below the entries this adds. Empty where there is no shim: the vendored binding is `linux/x64`, so
# another platform has nothing to satisfy.
{ lib, stdenv, onnxruntime, onnxruntimeShim ? null }:
lib.optionalString (onnxruntimeShim != null) ''
  export ONNXRUNTIME_LIB_PATH="${onnxruntime}/lib"
  export LD_LIBRARY_PATH="${onnxruntimeShim}/lib:${stdenv.cc.cc.lib}/lib''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
''
