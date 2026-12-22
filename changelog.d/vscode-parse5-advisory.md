### Security

- The VS Code extension's `parse5` HTML parser, which its Blockly library brings in, moves from 8.0.1 to 8.1.1 past
  advisory GHSA-wp8c-jm64-5g84: a text with two low surrogates in a row made it throw.
