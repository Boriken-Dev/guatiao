% This Source Code Form is subject to the terms of the Mozilla Public
% License, v. 2.0. If a copy of the MPL was not distributed with this
% file, You can obtain one at https://mozilla.org/MPL/2.0/.

function a = wiping_alloc()
%WIPING_ALLOC  The core library's wiping allocator.
%
%   a = guatiao.wiping_alloc() returns the Allocator that overwrites freed
%   memory before releasing it. Values built in it (via guatiao.Value,
%   Tree.copy, guatiao.redact, guatiao.from_wire, guatiao.serde.parse, or a
%   sensitive kind slot) are wiped when closed or overwritten.

  a = guatiao.Allocator(guatiao_mex('alloc_wiping'));
end
