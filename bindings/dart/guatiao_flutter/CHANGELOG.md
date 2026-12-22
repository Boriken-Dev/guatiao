# Changelog

All notable changes to this package will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- The package: Flutter widgets for guatiao values, its first content a form
  renderer, `IntakeFormView` over a `FormModel` holding a guatiao value.

### Changed

- The widgets draw with `package:material_ui` in place of
  `package:flutter/material.dart`: an app gives them that package's `Theme`
  and `Material`. Flutter 3.47 (Dart 3.13) or later.
