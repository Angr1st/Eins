# Like Square on the same VPS, package a native release built outside the Nix
# sandbox: Trunk downloads wasm-bindgen and wasm-opt during its build.
# autoPatchelfHook switches the Linux executable to Nix's loader and libraries.
# Package each binary separately so bot and web updates don't restart the server.
{ lib, stdenv, autoPatchelfHook, binary ? "eins_server" }:
stdenv.mkDerivation {
  pname = if binary == "eins_server" then "eins" else "eins-bot";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ./bundle;
    fileset = ./bundle + "/${binary}";
  };
  nativeBuildInputs = [ autoPatchelfHook ];
  buildInputs = [ stdenv.cc.cc.lib ];
  dontConfigure = true;
  dontBuild = true;
  installPhase = ''
    runHook preInstall
    mkdir -p $out/bin
    cp ${binary} $out/bin/
    runHook postInstall
  '';
}
