# S2C 29716.1001 · SV09 源码

[中文](#zh) · [English](#en) · [한국어](#ko)

<a id="zh"></a>

## 中文

这份源码和 `S2C_29716.1001_x64_zh-CN_SV09.iso` 里的程序一一对应。ISO 的 SHA-256 是 `05a42d59ff67f789d8deb937c1260c5625d4cae80969e6d5eb64a5f5ab7437e3`。

1. [Arke/workspace-explorer](Arke/workspace-explorer)：桌面、任务栏、开始菜单、文件管理器，提交 `c0ea349c36c3`。旁边的 [Arke/shared](Arke/shared) 是它要用的共用库。
2. [Argus/argus-26100](Argus/argus-26100)：任务管理器，提交 `b6918bae8ed8`。旁边的 [Argus/shared](Argus/shared) 是它要用的共用库。文件夹名是沿用的，成品仍是 29716。
3. [patches](patches)：相对上游的完整补丁，和逐条的提交清单。
4. [UPSTREAM.md](UPSTREAM.md)：并到了上游的哪一个提交，哪些代码取自别的项目。
5. [BUILD.md](BUILD.md)：怎样编出这几个程序。
6. [Image](Image)：镜像怎样做出来的，两份应答文件，安装盘里 981 个文件的 SHA-256。
7. [licenses](licenses) 和 [NOTICE.txt](NOTICE.txt)：许可证正文和声明，与镜像里的相同。

两个程序的每项改动写在各自的 [S2C_29716_MODIFICATIONS.md](Arke/workspace-explorer/S2C_29716_MODIFICATIONS.md) 和 [S2C-CHANGES.md](Argus/argus-26100/S2C-CHANGES.md)。

这里没有微软的源代码，也没有 Windows 映像、编译器、依赖缓存和激活材料。只有这份源码做不出整张 ISO。

核对文件（Python 3.10 以上，只读，不联网）。请用 Release 里的 Sources.zip 来核对，git 检出时可能改动换行符。

```powershell
python -I -B check.py
python -I -B check.py --iso ..\S2C_29716.1001_x64_zh-CN_SV09.iso
```

<a id="en"></a>

## English

This source matches the programs inside `S2C_29716.1001_x64_zh-CN_SV09.iso`. The SHA-256 of that ISO is given above.

1. [Arke/workspace-explorer](Arke/workspace-explorer): desktop, taskbar, Start menu and file manager, commit `c0ea349c36c3`. It needs [Arke/shared](Arke/shared) beside it.
2. [Argus/argus-26100](Argus/argus-26100): Task Manager, commit `b6918bae8ed8`. It needs [Argus/shared](Argus/shared) beside it. The folder name is an old one. The build is 29716.
3. [patches](patches): the full patches against upstream and the list of every commit.
4. [UPSTREAM.md](UPSTREAM.md): the upstream commits we merged and the code taken from other projects.
5. [BUILD.md](BUILD.md): how to build the programs.
6. [Image](Image): how the image was made, both answer files, and the SHA-256 of all 981 files on the disc.
7. [licenses](licenses) and [NOTICE.txt](NOTICE.txt): the same licence texts and notice as in the image.

Every change is described in [S2C_29716_MODIFICATIONS.md](Arke/workspace-explorer/S2C_29716_MODIFICATIONS.md) for Arke and [S2C-CHANGES.md](Argus/argus-26100/S2C-CHANGES.md) for Argus, in Chinese.

There is no Microsoft source code here, and no Windows image, compiler, dependency cache or activation material. The source alone does not produce the whole ISO.

To check the files, run the two commands above with Python 3.10 or later. They only read, and need no network. Use Sources.zip from the release, because a git checkout may change line endings.

<a id="ko"></a>

## 한국어

이 소스는 `S2C_29716.1001_x64_zh-CN_SV09.iso`에 들어 있는 프로그램과 일치합니다. ISO의 SHA-256은 위에 있습니다.

1. [Arke/workspace-explorer](Arke/workspace-explorer): 바탕 화면, 작업 표시줄, 시작 메뉴, 파일 관리자입니다. 커밋 `c0ea349c36c3`. 옆에 있는 [Arke/shared](Arke/shared)가 함께 필요합니다.
2. [Argus/argus-26100](Argus/argus-26100): 작업 관리자입니다. 커밋 `b6918bae8ed8`. 옆에 있는 [Argus/shared](Argus/shared)가 함께 필요합니다. 폴더 이름은 예전 것이며 빌드는 29716입니다.
3. [patches](patches): 업스트림에 대한 전체 패치와 모든 커밋 목록입니다.
4. [UPSTREAM.md](UPSTREAM.md): 어느 업스트림 커밋까지 병합했는지, 다른 프로젝트에서 무엇을 가져왔는지 적었습니다.
5. [BUILD.md](BUILD.md): 프로그램을 빌드하는 방법입니다.
6. [Image](Image): 이미지를 만든 과정, 응답 파일 두 개, 디스크에 든 파일 981개의 SHA-256입니다.
7. [licenses](licenses), [NOTICE.txt](NOTICE.txt): 이미지에 든 것과 같은 라이선스 전문과 고지입니다.

변경 사항은 Arke의 [S2C_29716_MODIFICATIONS.md](Arke/workspace-explorer/S2C_29716_MODIFICATIONS.md)와 Argus의 [S2C-CHANGES.md](Argus/argus-26100/S2C-CHANGES.md)에 중국어로 적혀 있습니다.

Microsoft 소스 코드, Windows 이미지, 컴파일러, 의존성 캐시, 정품 인증 자료는 없습니다. 이 소스만으로는 ISO 전체를 만들 수 없습니다.

파일을 확인하려면 Python 3.10 이상에서 위의 두 명령을 실행하세요. 읽기만 하고 네트워크도 쓰지 않습니다. git으로 받으면 줄바꿈이 바뀔 수 있으니 Release의 Sources.zip으로 확인하세요.
