import * as assert from "assert";
import * as vscode from "vscode";

// Specification 25 §12.2 and specification 14 §6.6.12: hovering a setting in runtime.toml, io.toml, simulation.toml,
// ads.toml, opcua_client.toml, fleet.toml or trust.toml, also a driver's setting in io.toml, shows the runtime's own
// description of it, and hovering a setting of the project's settings file, trust-lsp.toml, shows the language server's
// own; each ends with a link to the file's reference page, and a value has no hover, except a variable's name, which
// shows its declaration's hover and goes to its declaration (specification 25 §12.6). A heading lists its settings
// and a setting of fixed choices its values, each on a line of its own, with the default on a line of its own.
// The language server registers the
// opening, changes, closing and hover of the files with the client when the session starts, and VS Code's language
// client honours that; the descriptions themselves are proven by trust-lsp's Rust tests. Catches a server whose
// registration the real client never acts on, so that VS Code never sends the file and no setting has a hover. While
// trust-lsp.toml is open, Problems shows its warnings, and closing it takes them away; catches a warning that outlives
// the open file and keeps the gates of Start and Debug shut (specification 25 §6.6).

const REFERENCE =
  "[runtime.toml reference](https://johannespettersson80.github.io/trust-platform/reference/config/runtime-toml/)";

const IO_REFERENCE =
  "[io.toml reference](https://johannespettersson80.github.io/trust-platform/reference/config/io-toml/)";

const SIMULATION_REFERENCE =
  "[simulation.toml reference](https://johannespettersson80.github.io/trust-platform/reference/config/simulation-toml/)";

const ADS_REFERENCE =
  "[ads.toml reference](https://johannespettersson80.github.io/trust-platform/reference/config/ads-toml/)";

const OPCUA_CLIENT_REFERENCE =
  "[opcua_client.toml reference](https://johannespettersson80.github.io/trust-platform/" +
  "reference/config/opcua-client-toml/)";

const TRUST_LSP_REFERENCE =
  "[trust-lsp.toml reference](https://johannespettersson80.github.io/trust-platform/reference/config/trust-lsp-toml/)";

const FLEET_REFERENCE =
  "[fleet.toml reference](https://johannespettersson80.github.io/trust-platform/reference/config/fleet-toml/)";

const TRUST_REFERENCE =
  "[trust.toml reference](https://johannespettersson80.github.io/trust-platform/reference/config/trust-toml/)";

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/** The text of every hover at `position`, as VS Code gathers it from all hover providers. */
async function hoverTexts(uri: vscode.Uri, position: vscode.Position): Promise<string[]> {
  const hovers =
    (await vscode.commands.executeCommand<vscode.Hover[]>("vscode.executeHoverProvider", uri, position)) ?? [];
  return hovers.flatMap((hover) =>
    hover.contents.map((content) => (typeof content === "string" ? content : content.value))
  );
}

/** The codes of the diagnostics that Problems shows for `uri` once `done` holds for them, or after 20 s. */
async function diagnosticCodesWhen(uri: vscode.Uri, done: (codes: string[]) => boolean): Promise<string[]> {
  const deadline = Date.now() + 20000;
  for (;;) {
    const codes = vscode.languages
      .getDiagnostics(uri)
      .map((diagnostic) => String(typeof diagnostic.code === "object" ? diagnostic.code.value : diagnostic.code));
    if (done(codes) || Date.now() > deadline) {
      return codes;
    }
    await delay(250);
  }
}

/**
 * Opens `uri` as the user opens a file, so that closing its editor closes it at once: VS Code keeps a document that
 * `openTextDocument` opened for up to 3 minutes after its editor closes. It returns that document, with the earlier
 * case's text, to a later case that writes the same path (checklist G637), and keeps the diagnostics of the file in
 * Problems with it, such as the error that the runtime finds in a runtime.toml that gives only one section
 * (specification 25 §12.3), which would shut the gates of Start and Debug in later suites.
 */
async function openAsUser(uri: vscode.Uri): Promise<void> {
  await vscode.commands.executeCommand("vscode.open", uri, { preview: false });
  // The case's own text, not a document that an earlier case left open at the same path (checklist G637).
  const written = Buffer.from(await vscode.workspace.fs.readFile(uri)).toString("utf8");
  const deadline = Date.now() + 10000;
  let opened = vscode.window.activeTextEditor?.document;
  while (opened?.getText() !== written && Date.now() < deadline) {
    await delay(100);
    opened = vscode.window.activeTextEditor?.document;
  }
  assert.strictEqual(opened?.uri.toString(), uri.toString(), `Expected ${uri.fsPath} in the active editor`);
  assert.strictEqual(opened?.getText(), written, `Expected ${uri.fsPath} as the case wrote it, not an earlier case's`);
}

/** The files below `folder` for which Problems shows diagnostics, once there are none, or after 20 s. */
async function filesWithProblemsWhenNone(folder: vscode.Uri): Promise<string[]> {
  const below = folder.toString() + "/";
  const deadline = Date.now() + 20000;
  for (;;) {
    const files = vscode.languages
      .getDiagnostics()
      .filter(([uri, diagnostics]) => uri.toString().startsWith(below) && diagnostics.length > 0)
      .map(([uri]) => uri.fsPath);
    if (files.length === 0 || Date.now() > deadline) {
      return files;
    }
    await delay(250);
  }
}

/** The hover texts at `position` once one of them mentions `expected`, which the server sends once it has started. */
async function waitForHover(uri: vscode.Uri, position: vscode.Position, expected: string): Promise<string[]> {
  const deadline = Date.now() + 30000;
  let texts: string[] = [];
  while (Date.now() < deadline) {
    texts = await hoverTexts(uri, position);
    if (texts.some((text) => text.includes(expected))) {
      return texts;
    }
    await delay(250);
  }
  assert.fail(`No hover mentions ${expected}; hovers: ${JSON.stringify(texts)}`);
}

suite("Configuration file hover (VS Code)", function () {
  this.timeout(60000);
  let folder: vscode.Uri;

  suiteSetup(async () => {
    const workspaceFolder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(workspaceFolder, "Expected a workspace folder for tests.");
    folder = vscode.Uri.joinPath(workspaceFolder.uri, "tmp", "config-hover");
    await vscode.workspace.fs.createDirectory(folder);
    const serverPath = process.env.ST_LSP_TEST_SERVER ?? "";
    assert.ok(serverPath.length > 0, "ST_LSP_TEST_SERVER is not set.");
    await vscode.workspace
      .getConfiguration("trust")
      .update("languageServer.executablePath", serverPath, vscode.ConfigurationTarget.Workspace);
    await vscode.extensions.getExtension("trust-platform.trust-lsp")?.activate();
  });

  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    // The next case writes the same paths: it starts once their documents are closed (checklist G637).
    const below = folder.toString() + "/";
    const deadline = Date.now() + 10000;
    while (
      vscode.workspace.textDocuments.some((document) => document.uri.toString().startsWith(below)) &&
      Date.now() < deadline
    ) {
      await delay(100);
    }
  });

  suiteTeardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    const left = await filesWithProblemsWhenNone(folder);
    try {
      await vscode.workspace.fs.delete(folder, { recursive: true, useTrash: false });
    } catch {
      // Ignore cleanup failures in test teardown.
    }
    assert.deepStrictEqual(left, [], "Expected no diagnostics of the suite's files once their editors are closed");
  });

  test("hovering a setting shows the runtime's description and the reference link; a value has none", async () => {
    const uri = vscode.Uri.joinPath(folder, "runtime.toml");
    await vscode.workspace.fs.writeFile(uri, Buffer.from('[runtime.mesh]\nconnect = ["tcp/10.0.0.2:5200"]\n'));
    await openAsUser(uri);

    const texts = await waitForHover(uri, new vscode.Position(1, 2), "runtime.mesh.connect");
    const hover = texts.find((text) => text.includes("runtime.mesh.connect")) ?? "";
    assert.ok(
      hover.startsWith("**`runtime.mesh.connect`** · list of texts · optional"),
      `Expected the setting's name, kind and requirement first: ${hover}`
    );
    assert.ok(hover.includes("The peers or routers to connect to"), `Expected the runtime's description: ${hover}`);
    assert.ok(hover.endsWith(REFERENCE), `Expected the reference link last: ${hover}`);

    const onValue = await hoverTexts(uri, new vscode.Position(1, 14));
    assert.ok(
      !onValue.some((text) => text.includes(REFERENCE)),
      `Expected no hover on a value: ${JSON.stringify(onValue)}`
    );
  });

  test("hovering a heading lists its settings, and a setting of fixed choices lists its values", async () => {
    const uri = vscode.Uri.joinPath(folder, "runtime.toml");
    await vscode.workspace.fs.writeFile(uri, Buffer.from('[runtime.web]\nauth = "token"\n'));
    await openAsUser(uri);

    const headingTexts = await waitForHover(uri, new vscode.Position(0, 10), "**`runtime.web`**");
    const heading = headingTexts.find((text) => text.startsWith("**`runtime.web`**")) ?? "";
    assert.ok(
      heading.includes('\n\n**Settings**\n- **`auth`** · text: `"local"` or `"token"`. Default: `"local"`.\n'),
      `Expected the section's settings, one line each: ${heading}`
    );
    assert.ok(heading.endsWith(REFERENCE), `Expected the reference link last: ${heading}`);

    const settingTexts = await waitForHover(uri, new vscode.Position(1, 1), "**`runtime.web.auth`**");
    const setting = settingTexts.find((text) => text.startsWith("**`runtime.web.auth`**")) ?? "";
    assert.ok(
      setting.includes('\n\n**Values**\n- **`"local"`**: Admits a browser on the runtime\'s own computer'),
      `Expected the values, one line each with what it means: ${setting}`
    );
    assert.ok(
      setting.includes('\n\n**Default:** `"local"`\n'),
      `Expected the default on a line of its own: ${setting}`
    );
  });

  test("hovering a setting in io.toml shows the runtime's description and io.toml's reference link", async () => {
    const uri = vscode.Uri.joinPath(folder, "io.toml");
    await vscode.workspace.fs.writeFile(
      uri,
      Buffer.from('[[io.drivers]]\nname = "modbus-tcp"\nparams = { unit_id = 2 }\n')
    );
    await openAsUser(uri);

    const texts = await waitForHover(uri, new vscode.Position(1, 1), "io.drivers[].name");
    const hover = texts.find((text) => text.includes("io.drivers[].name")) ?? "";
    assert.ok(
      hover.startsWith("**`io.drivers[].name`** · text · required"),
      `Expected the setting's name, kind and requirement first: ${hover}`
    );
    assert.ok(
      hover.includes("The driver's name, or another name of it"),
      `Expected the runtime's description: ${hover}`
    );
    assert.ok(hover.endsWith(IO_REFERENCE), `Expected io.toml's reference link last: ${hover}`);

    const driverTexts = await waitForHover(uri, new vscode.Position(2, 12), "io.drivers[].params.unit_id");
    const driverHover = driverTexts.find((text) => text.includes("io.drivers[].params.unit_id")) ?? "";
    assert.ok(
      driverHover.startsWith("**`io.drivers[].params.unit_id`** · whole number · optional"),
      `Expected the driver's setting below its params: ${driverHover}`
    );
    assert.ok(
      driverHover.includes("The unit identifier that every request carries"),
      `Expected the driver's description: ${driverHover}`
    );
  });

  test("hovering a setting in simulation.toml shows the runtime's description and the file's reference", async () => {
    const uri = vscode.Uri.joinPath(folder, "simulation.toml");
    await vscode.workspace.fs.writeFile(uri, Buffer.from('[simulation]\nseed = "random"\ntime_scale = 8\n'));
    await openAsUser(uri);

    const texts = await waitForHover(uri, new vscode.Position(2, 3), "simulation.time_scale");
    const hover = texts.find((text) => text.includes("simulation.time_scale")) ?? "";
    assert.ok(
      hover.startsWith("**`simulation.time_scale`** · whole number · optional"),
      `Expected the setting's name, kind and requirement first: ${hover}`
    );
    assert.ok(
      hover.includes("How many times faster than real time the simulation runs"),
      `Expected the runtime's description: ${hover}`
    );
    assert.ok(hover.endsWith(SIMULATION_REFERENCE), `Expected simulation.toml's reference link last: ${hover}`);

    const seedTexts = await waitForHover(uri, new vscode.Position(1, 1), "simulation.seed");
    const seedHover = seedTexts.find((text) => text.includes("simulation.seed")) ?? "";
    assert.ok(
      seedHover.startsWith("**`simulation.seed`** · whole number or text · optional"),
      `Expected both kinds of the seed: ${seedHover}`
    );
  });

  test("hovering a plant's parameter in simulation.toml names it below the list of plants", async () => {
    const plants = vscode.Uri.joinPath(folder, "plants");
    await vscode.workspace.fs.createDirectory(plants);
    const uri = vscode.Uri.joinPath(plants, "simulation.toml");
    const text =
      '[[plants]]\nid = "tank"\nmodel = "first_order"\ncommand_sources = ["%QL0"]\n' +
      'feedback_targets = ["%IL0"]\n[plants.parameters]\ntime_constant_s = 5.0\n';
    await vscode.workspace.fs.writeFile(uri, Buffer.from(text));
    await openAsUser(uri);

    const name = "plants[].parameters.time_constant_s";
    const texts = await waitForHover(uri, new vscode.Position(6, 3), name);
    const hover = texts.find((text) => text.includes(name)) ?? "";
    assert.ok(
      hover.startsWith("**`plants[].parameters.time_constant_s`** · number · optional"),
      `Expected the parameter's name, kind and requirement first: ${hover}`
    );
    assert.ok(
      hover.includes("`first_order` and `first_order_dead_time` need it"),
      `Expected the models that take the parameter: ${hover}`
    );
    assert.ok(hover.endsWith(SIMULATION_REFERENCE), `Expected simulation.toml's reference link last: ${hover}`);
  });

  test("hovering a key of a plant's per-command actuator in simulation.toml names it below the plant", async () => {
    const actuators = vscode.Uri.joinPath(folder, "actuators");
    await vscode.workspace.fs.createDirectory(actuators);
    const uri = vscode.Uri.joinPath(actuators, "simulation.toml");
    const text =
      '[[plants]]\nid = "mixer"\nmodel = "state_space"\ncommand_sources = ["%QL0", "%QL8"]\n' +
      'feedback_targets = ["%IL0"]\nactuators = [{ kind = "on-off", minimum = 0.0, maximum = 1.0 }, {}]\n';
    await vscode.workspace.fs.writeFile(uri, Buffer.from(text));
    await openAsUser(uri);

    const name = "plants[].actuators[].kind";
    const texts = await waitForHover(uri, new vscode.Position(5, 16), name);
    const hover = texts.find((text) => text.includes(name)) ?? "";
    assert.ok(
      hover.startsWith("**`plants[].actuators[].kind`** · text · optional"),
      `Expected the key's name, kind and requirement first: ${hover}`
    );
    assert.ok(
      hover.includes(
        '\n\n**Values**\n- **`"continuous"`**: Follows the command.\n' +
          '- **`"on-off"`**: Switches between `minimum` and `maximum`'
      ),
      `Expected the actuator's kinds listed, each with what it does: ${hover}`
    );
    assert.ok(hover.includes('\n\n**Default:** `"continuous"`\n'), `Expected the default on its own line: ${hover}`);
    assert.ok(hover.endsWith(SIMULATION_REFERENCE), `Expected simulation.toml's reference link last: ${hover}`);
  });

  test("hovering a setting in ads.toml shows the runtime's description and ads.toml's reference link", async () => {
    const uri = vscode.Uri.joinPath(folder, "ads.toml");
    const text =
      '[[connections]]\nname = "line1"\ntarget_net_id = "5.23.91.12.1.1"\nhost = "192.168.10.5"\n' +
      'transport = "plain"\ninsecure_transport = true\n';
    await vscode.workspace.fs.writeFile(uri, Buffer.from(text));
    await openAsUser(uri);

    const name = "connections[].transport";
    const texts = await waitForHover(uri, new vscode.Position(4, 2), name);
    const hover = texts.find((text) => text.includes(name)) ?? "";
    assert.ok(
      hover.startsWith("**`connections[].transport`** · text · optional"),
      `Expected the setting's name, kind and requirement first: ${hover}`
    );
    assert.ok(hover.includes("Secure ADS, which is reserved"), `Expected the runtime's description: ${hover}`);
    assert.ok(hover.endsWith(ADS_REFERENCE), `Expected ads.toml's reference link last: ${hover}`);
  });

  test("hovering a setting in opcua_client.toml shows the runtime's description and the file's reference", async () => {
    const uri = vscode.Uri.joinPath(folder, "opcua_client.toml");
    const text =
      '[[connections]]\nname = "line1"\nendpoint_url = "opc.tcp://192.168.10.20:4840"\n' +
      'security_policy = "basic256sha256"\nsecurity_mode = "sign_and_encrypt"\n';
    await vscode.workspace.fs.writeFile(uri, Buffer.from(text));
    await openAsUser(uri);

    const name = "connections[].security_mode";
    const texts = await waitForHover(uri, new vscode.Position(4, 2), name);
    const hover = texts.find((text) => text.includes(name)) ?? "";
    assert.ok(
      hover.startsWith("**`connections[].security_mode`** · text · optional"),
      `Expected the setting's name, kind and requirement first: ${hover}`
    );
    assert.ok(
      hover.includes("How the connection's messages are protected"),
      `Expected the runtime's description: ${hover}`
    );
    assert.ok(
      hover.endsWith(OPCUA_CLIENT_REFERENCE),
      `Expected opcua_client.toml's reference link last: ${hover}`
    );
  });

  test("hovering a runtime's setting in fleet.toml names it below the list of runtimes", async () => {
    const uri = vscode.Uri.joinPath(folder, "fleet.toml");
    const text =
      '[[runtime]]\nname = "cell-1"\npath = "cell-1"\ncontrol_endpoint = "tcp://127.0.0.1:9900"\nweb_port = 18080\n';
    await vscode.workspace.fs.writeFile(uri, Buffer.from(text));
    await openAsUser(uri);

    const name = "runtime[].control_endpoint";
    const texts = await waitForHover(uri, new vscode.Position(3, 4), name);
    const hover = texts.find((text) => text.includes(name)) ?? "";
    assert.ok(
      hover.startsWith("**`runtime[].control_endpoint`** · text · required"),
      `Expected the setting's name, kind and requirement first: ${hover}`
    );
    assert.ok(hover.endsWith(FLEET_REFERENCE), `Expected fleet.toml's reference link last: ${hover}`);
  });

  test("hovering a service's setting in trust.toml names it below the service's name", async () => {
    const uri = vscode.Uri.joinPath(folder, "trust.toml");
    const text = '[services.recipe]\nheartbeat = "500ms"\ncredentials = "secrets/recipe.token"\n';
    await vscode.workspace.fs.writeFile(uri, Buffer.from(text));
    await openAsUser(uri);

    const name = "services.recipe.heartbeat";
    const texts = await waitForHover(uri, new vscode.Position(1, 3), name);
    const hover = texts.find((text) => text.includes(name)) ?? "";
    assert.ok(
      hover.startsWith("**`services.recipe.heartbeat`** · text · required"),
      `Expected the setting's name, kind and requirement first: ${hover}`
    );
    assert.ok(hover.endsWith(TRUST_REFERENCE), `Expected trust.toml's reference link last: ${hover}`);
  });

  test("hovering a package's setting in trust-lsp.toml names it below the package's name", async function () {
    this.timeout(90000);
    const uri = vscode.Uri.joinPath(folder, "trust-lsp.toml");
    const text = '[project]\nvendor_profile = "codesys"\n\n[dependencies]\nMyLib = { path = "../my_lib" }\n';
    await vscode.workspace.fs.writeFile(uri, Buffer.from(text));
    // Opened as the user opens a file, so that closing its editor closes it at once: VS Code keeps a document that
    // `openTextDocument` opened for up to 3 minutes after its editor closes, and its warnings in Problems with it.
    await vscode.commands.executeCommand("vscode.open", uri, { preview: false });

    let open: string[] = [];
    try {
      const name = "dependencies.MyLib.path";
      const texts = await waitForHover(uri, new vscode.Position(4, 11), name);
      const hover = texts.find((text) => text.includes(name)) ?? "";
      assert.ok(
        hover.startsWith("**`dependencies.MyLib.path`** · text · optional"),
        `Expected the setting's name, kind and requirement first: ${hover}`
      );
      assert.ok(hover.includes("The package's folder"), `Expected the language server's description: ${hover}`);
      assert.ok(hover.endsWith(TRUST_LSP_REFERENCE), `Expected trust-lsp.toml's reference link last: ${hover}`);
      open = await diagnosticCodesWhen(uri, (codes) => codes.includes("L001"));
    } finally {
      const tabs = vscode.window.tabGroups.all
        .flatMap((group) => group.tabs)
        .filter((tab) => tab.input instanceof vscode.TabInputText && tab.input.uri.toString() === uri.toString());
      await vscode.window.tabGroups.close(tabs);
    }
    assert.ok(open.includes("L001"), `Expected the warning that the package's folder does not exist: ${open}`);
    const closed = await diagnosticCodesWhen(uri, (codes) => codes.length === 0);
    assert.deepStrictEqual(closed, [], "Closing trust-lsp.toml takes its warnings out of Problems");
  });

  test("a variable's name in a setting goes to its declaration and shows its hover", async function () {
    this.timeout(90000);
    // Specification 25 §12.6. The names are the case's own, so that no other source of the workspace declares them,
    // and the configuration names the program's instance, as a project's does.
    const sources = vscode.Uri.joinPath(folder, "src");
    const source = vscode.Uri.joinPath(sources, "ConfigLinkProbe.st");
    const configuration = vscode.Uri.joinPath(sources, "ConfigLinkPlant.st");
    await vscode.workspace.fs.createDirectory(sources);
    await vscode.workspace.fs.writeFile(
      source,
      Buffer.from(
        "PROGRAM ConfigLinkProbe\nVAR\n    ConfigLinkSpeed : REAL;\nEND_VAR\n" +
          "ConfigLinkSpeed := ConfigLinkSpeed + 1.0;\nEND_PROGRAM\n"
      )
    );
    await vscode.workspace.fs.writeFile(
      configuration,
      Buffer.from(
        "CONFIGURATION ConfigLinkPlant\nRESOURCE ConfigLinkCpu ON PLC\n" +
          "    TASK ConfigLinkFast (INTERVAL := T#10ms, PRIORITY := 1);\n" +
          "    PROGRAM ConfigLinkMain WITH ConfigLinkFast : ConfigLinkProbe;\nEND_RESOURCE\nEND_CONFIGURATION\n"
      )
    );
    const uri = vscode.Uri.joinPath(folder, "runtime.toml");
    await vscode.workspace.fs.writeFile(
      uri,
      Buffer.from('[runtime.mesh]\npublish = ["ConfigLinkMain.ConfigLinkSpeed"]\n')
    );
    try {
      await openAsUser(source);
      await openAsUser(configuration);
      await openAsUser(uri);
      // Inside `ConfigLinkMain.ConfigLinkSpeed`, which starts at character 12 of the second line.
      const name = new vscode.Position(1, 30);
      const deadline = Date.now() + 30000;
      let targets: (vscode.Location | vscode.LocationLink)[] = [];
      while (targets.length === 0 && Date.now() < deadline) {
        targets =
          (await vscode.commands.executeCommand<(vscode.Location | vscode.LocationLink)[]>(
            "vscode.executeDefinitionProvider",
            uri,
            name
          )) ?? [];
        if (targets.length === 0) {
          await delay(250);
        }
      }
      assert.strictEqual(targets.length, 1, `Expected the declaration: ${JSON.stringify(targets)}`);
      const target = targets[0];
      const targetUri = "targetUri" in target ? target.targetUri : target.uri;
      const range = "targetUri" in target ? (target.targetSelectionRange ?? target.targetRange) : target.range;
      assert.strictEqual(targetUri.fsPath, source.fsPath, "Expected the source that declares the variable");
      assert.deepStrictEqual(
        [range.start.line, range.start.character],
        [2, 4],
        "Expected the declaration of ConfigLinkSpeed"
      );

      const texts = await waitForHover(uri, name, "ConfigLinkSpeed");
      assert.ok(
        texts.some((text) => text.includes("ConfigLinkSpeed") && text.includes("REAL")),
        `Expected the declaration's hover: ${JSON.stringify(texts)}`
      );
    } finally {
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      await vscode.workspace.fs.delete(sources, { recursive: true, useTrash: false });
    }
  });
});
