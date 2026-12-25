// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:material_ui/material_ui.dart';

/// Draws [text], a help, a note or a reason of a form, in [style]: what an
/// app gives a form to draw them its own way, in place of [FormProse].
typedef FormProseBuilder = Widget Function(
  BuildContext context,
  String text,
  TextStyle? style,
);

/// A text for a person with code in it, written as a doc comment writes it:
/// `` The `bw` program ``. The code is drawn as code, and a screen reader
/// hears the text without the marks.
///
/// Only that: code stands between two runs of the same number of
/// backticks, and a run with no other is drawn as it is. A text with no
/// code in it is a plain [Text].
///
/// Code has the font around it on a tint, and not a font of its own: a
/// page has none but those the app brings. An app that brings one gives it
/// in [codeStyle].
class FormProse extends StatelessWidget {
  const FormProse(
    this.text, {
    this.style,
    this.codeStyle,
    this.maxLines,
    this.overflow,
    super.key,
  });

  final String text;
  final TextStyle? style;

  /// What code has over [style]; `null` for a tint behind it.
  final TextStyle? codeStyle;
  final int? maxLines;
  final TextOverflow? overflow;

  /// [text] in its parts, code or not, in order, the marks left out.
  static List<({String text, bool code})> partsOf(String text) {
    final runs = RegExp('`+').allMatches(text).toList();
    final parts = <({String text, bool code})>[];
    var from = 0;
    for (var open = 0; open < runs.length; open++) {
      final length = runs[open].end - runs[open].start;
      final close = runs.indexWhere(
        (run) => run.end - run.start == length,
        open + 1,
      );
      if (close < 0) continue;
      if (runs[open].start > from) {
        parts.add((text: text.substring(from, runs[open].start), code: false));
      }
      var code = text.substring(runs[open].end, runs[close].start);
      // One space inside each mark is not of the code: it lets the code
      // begin or end with a backtick.
      if (code.length > 2 && code.startsWith(' ') && code.endsWith(' ')) {
        code = code.substring(1, code.length - 1);
      }
      parts.add((text: code, code: true));
      from = runs[close].end;
      open = close;
    }
    if (from < text.length) {
      parts.add((text: text.substring(from), code: false));
    }
    return parts;
  }

  /// [text] with the marks of its code left out: what is said, or shown
  /// where only plain text can be.
  static String plain(String text) =>
      [for (final part in partsOf(text)) part.text].join();

  @override
  Widget build(BuildContext context) {
    final parts = partsOf(text);
    if (!parts.any((part) => part.code)) {
      return Text(text, style: style, maxLines: maxLines, overflow: overflow);
    }
    final code =
        codeStyle ??
        TextStyle(
          backgroundColor: Theme.of(context)
              .colorScheme
              .surfaceContainerHighest,
        );
    return Text.rich(
      TextSpan(
        children: [
          for (final part in parts)
            TextSpan(text: part.text, style: part.code ? code : null),
        ],
      ),
      style: style,
      maxLines: maxLines,
      overflow: overflow,
    );
  }
}
