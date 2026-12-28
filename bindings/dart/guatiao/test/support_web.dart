// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// The suite's setup in a browser: a hybrid isolate on the test machine
/// serves the module over loopback and reads the repository's files.
library;

import 'dart:async';

import 'package:guatiao/guatiao.dart' as guatiao;
import 'package:stream_channel/stream_channel.dart';
import 'package:test/test.dart';

/// `true` under dart2js, where an `int` is a JavaScript number and holds
/// an integer exactly only up to 2^53.
const bool jsNumbers = identical(1, 1.0);

/// The suite runs in a browser.
const bool onWeb = true;

/// Serves the module `GUATIAO_WASM` names (default the application
/// library's release build) at `/module.wasm`, with the header a page on
/// another port fetches it with; `/page.wasm` answers 200 with an HTML
/// page, `/broken.wasm` 500 and any other path 404. Answers each list of
/// path parts sent on the channel with that repository file's text.
const String _machine = r'''
import 'dart:convert';
import 'dart:io';
import 'package:stream_channel/stream_channel.dart';

Future<void> hybridMain(StreamChannel channel) async {
  var dir = Directory.current.absolute;
  while (!File('${dir.path}/Cargo.toml').existsSync() ||
      !Directory('${dir.path}/crates').existsSync()) {
    dir = dir.parent;
  }
  final named = Platform.environment['GUATIAO_WASM'];
  final module = File(named != null && named.isNotEmpty
      ? named
      : '${dir.path}/target/wasm32-unknown-unknown/release/myapp.wasm');
  final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
  server.listen((request) async {
    request.response.headers.set('Access-Control-Allow-Origin', '*');
    if (request.uri.path == '/module.wasm' && module.existsSync()) {
      request.response.headers.contentType = ContentType('application', 'wasm');
      request.response.add(module.readAsBytesSync());
    } else if (request.uri.path == '/page.wasm') {
      request.response.headers.contentType = ContentType.html;
      request.response.write('<!DOCTYPE html><title>app</title>');
    } else if (request.uri.path == '/broken.wasm') {
      request.response.statusCode = 500;
    } else {
      request.response.statusCode = 404;
    }
    await request.response.close();
  });
  channel.stream.listen((parts) {
    final file = File([dir.path, ...(parts as List).cast<String>()].join('/'));
    channel.sink.add(utf8.decode(file.readAsBytesSync()));
  });
  channel.sink.add(server.port);
}
''';

StreamChannel<Object?>? _channel;
StreamIterator<Object?>? _answers;
int? _port;

Future<StreamIterator<Object?>> _machineAnswers() async {
  final known = _answers;
  if (known != null) return known;
  final channel = _channel = spawnHybridCode(_machine, stayAlive: true);
  final answers = _answers = StreamIterator<Object?>(channel.stream);
  await answers.moveNext();
  _port = (answers.current! as num).toInt();
  return answers;
}

/// Where the test machine serves the module.
Future<Uri> moduleUrl() async {
  await _machineAnswers();
  return Uri.parse('http://127.0.0.1:$_port/module.wasm');
}

/// Loads the module once for the whole suite, through `loadModule`.
Future<void> setUpLibrary() async {
  if (!_loaded) {
    await guatiao.loadModule(await moduleUrl());
    _loaded = true;
  }
}

bool _loaded = false;

/// The repository's file at [parts], as text.
Future<String> readRepoText(List<String> parts) async {
  final answers = await _machineAnswers();
  _channel!.sink.add(parts);
  await answers.moveNext();
  return answers.current! as String;
}

/// guatiao-remote-server on loopback over WebSocket, started on the test
/// machine by `remote_server.dart`: the URL it serves, and what stops it.
Future<(Uri, Future<void> Function())> remoteServer() => _hybridServer(null);

/// The same at server TLS over `wss://`: its URL, no fingerprint (the
/// browser judges the certificate; the test profile takes any), and what
/// stops it.
Future<(Uri, String?, Future<void> Function())> serverTlsServer() async {
  final (url, stop) = await _hybridServer('server-tls');
  return (url, null, stop);
}

/// The same over WebTransport at [security] (`server-tls`, `none`,
/// `mutual-tls`): its URL, the certificate hashes a page pins (the one
/// presented and the next), and what stops it.
Future<(Uri, List<String>, Future<void> Function())> webTransportServer(
  String security,
) async {
  final (said, stop) = await _hybrid('https $security');
  final words = said.split(' ');
  return (Uri.parse(words.first), words.sublist(1), stop);
}

/// The WebTransport server that sends every datagram back, at none: its
/// URL, the certificate hashes a page pins, and what stops it.
Future<(Uri, List<String>, Future<void> Function())>
datagramEchoServer() async {
  final (said, stop) = await _hybrid('datagram-echo');
  final words = said.split(' ');
  return (Uri.parse(words.first), words.sublist(1), stop);
}

Future<(Uri, Future<void> Function())> _hybridServer(String? message) async {
  final (said, stop) = await _hybrid(message);
  return (Uri.parse(said.split(' ').first), stop);
}

Future<(String, Future<void> Function())> _hybrid(String? message) async {
  final channel = spawnHybridUri(
    'remote_server.dart',
    message: message,
    stayAlive: true,
  );
  final answers = StreamIterator<Object?>(channel.stream);
  await answers.moveNext();
  final said = answers.current! as String;
  if (said.startsWith('error: ')) throw StateError(said.substring(7));
  return (
    said,
    () async {
      channel.sink.add('stop');
      await answers.moveNext();
      await channel.sink.close();
    },
  );
}

/// The directory of the native libraries: there are none on the web.
String libraryDir() =>
    throw UnsupportedError('a page loads a module, not a directory');
