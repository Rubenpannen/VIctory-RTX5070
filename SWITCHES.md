# This fork's switches

The `DARNER_*` environment variables this fork adds to Darner, with what each does, its default
(what applies when the variable is not set) and the values it takes. Darner's own switches are in
the README's table "Every DARNER_ setting". Where this file and the comment where a switch is
read disagree, the comment is right.

- **Diagnostics build only**: the switch exists only in a build with `--features diagnostics`
  (`target\diag`); a release build ignores it.

| Name | Description | Default | Possible values |
|---|---|---|---|
