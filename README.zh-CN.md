# ShotHarbor

[English](README.md) | 简体中文

**找到镜头，而不只是找到文件。**

ShotHarbor 是本地图片与视频素材库的语义搜索引擎。它把视频切成可搜索的时间段，使用 CLIP 为关键帧生成向量，并返回素材路径与准确的时间范围。

目标是 VJ、视频剪辑师、活动制作团队和素材量较大的创作者。第一里程碑提供 Rust 核心和 CLI，桌面 UI、Resolume 与剪辑软件交接将在后续实现。

## 功能

- 递归索引常见图片和视频格式，不跟随符号链接。
- 按时间窗切分视频并提取代表帧。
- 通过 ONNX Runtime 和 MobileCLIP2 在本地生成图像、文字向量。
- 使用 SQLite 保存素材、时间段、关键帧路径和向量。
- 使用余弦相似度排序。
- 返回直接路径与起止时间，而不只是匹配图片。
- 明确记录模型，避免不同向量空间混用。

## 要求

- 使用 Release 程序的普通用户不需要安装 Rust。
- 从源码构建时需要 Rust 1.95 或更新版本。
- `ffmpeg`、`ffprobe` 位于 `PATH`。
- 首次使用默认需要联网下载模型，或通过参数指定本地模型目录。

默认模型为 `RuteNL/MobileCLIP2-S3-OpenCLIP-ONNX`。
离线或镜像环境可以使用 `--model-dir` 指向已转换的本地模型目录。

## 构建与使用

```powershell
cargo build --release -p shotharbor-cli
.\target\release\shotharbor.exe index "E:\Media" --interval 4
.\target\release\shotharbor.exe search "blue stage lights, slow motion"
.\target\release\shotharbor.exe stats
```

Windows 构建会把 ONNX Runtime 静态链接进程序，并在同目录附带 `DirectML.dll`，移动发布文件时请保持两者在一起。

## 当前限制

- 视频暂按固定时间窗切分，尚未做场景边界检测。
- 当前使用本地精确余弦排序，尚未加入向量索引。
- 默认模型更适合英文查询。
- 目前只有 CLI，没有桌面 UI。
- RustSec 将传递依赖 `paste` 标记为停止维护；目前没有已知漏洞，来自分词器和图像依赖树。

## 隐私

- ShotHarbor 不上传媒体文件。
- 首次运行模型时可能访问 Hugging Face 下载模型。
- SQLite 与关键帧缓存包含本地路径和媒体内容，请勿公开分享。
