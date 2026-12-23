# Changelog

All notable changes to this package will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `FieldSchema.oneOrManyArm`: recognizes an `anyOf` of one single-value arm
  and one `array` arm (null aside, in either order, with `minItems` at most
  1) whose `items` accept that kind.
- `IntakeFormView` and `FormModel` draw one-or-many `anyOf` fields (text,
  numbers, `enum`, `format`, `pattern`, and widget hints) as the list control
  over the array arm's `items`, checking individual entries against `items`
  and whole values against the `anyOf` when the arms differ: an untouched
  held one-entry list stays a list until edited, an edited one-entry list
  becomes the value itself, two or more become a list, and an emptied list
  writes `[]`.
- Sensitive lists and one-or-many fields mask every held entry and obscure
  the entry box with a reveal toggle for newly typed input.
- Any other `anyOf` with an array arm that no editable control fits keeps a
  held list read-only instead of drawing a text field that writes text over
  it.
- The package: Flutter widgets for guatiao values, its first content a form
  renderer, `IntakeFormView` over a `FormModel` holding a guatiao value.

### Changed

- The widgets draw with `package:material_ui` in place of
  `package:flutter/material.dart`: an app gives them that package's `Theme`
  and `Material`. Flutter 3.47 (Dart 3.13) or later.
