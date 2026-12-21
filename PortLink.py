import ctypes
import queue
import tkinter as tk
from tkinter import ttk

from session import Session
from tunnel import LOCAL, parse_code, port_list, port_number


INK = "#132c45"
TEXT = "#1b3651"
MUTED = "#567089"
BG = "#f2f6fa"
BLUE = "#1464c0"
TEAL = "#087565"
RED = "#b33827"
FONT = "Microsoft YaHei UI"


def label(parent, text, color=TEXT, size=10, bold=False):
    return tk.Label(parent, text=text, font=(FONT, size, "bold" if bold else "normal"),
                    bg=parent["bg"], fg=color, anchor="w", borderwidth=0)


def button(parent, text, action, color=BLUE):
    return tk.Button(parent, text=text, command=action, bg=color, fg="white",
                     activebackground=INK, activeforeground="white", disabledforeground="#adbed0",
                     borderwidth=0, padx=16, pady=7, cursor="hand2", font=(FONT, 10, "bold"))


def row(parent, top=12):
    frame = tk.Frame(parent, bg=parent["bg"])
    frame.pack(fill="x", pady=(top, 0))
    return frame


class App:
    def __init__(self, root):
        self.root = root
        self.session = None
        self.closing = False
        self.code = ""
        self.role = tk.StringVar(root, value="A")
        self.remote = tk.StringVar(root)
        self.local = tk.StringVar(root)
        self.pair = tk.StringVar(root)
        self.ports = tk.StringVar(root)
        root.title("PortLink  ·  双端端口映射")
        root.configure(bg=BG)
        root.option_add("*Font", (FONT, 10))
        root.protocol("WM_DELETE_WINDOW", self.exit)
        style = ttk.Style(root)
        style.theme_use("clam")
        style.configure("TEntry", padding=7, fieldbackground="white")
        style.configure("TCombobox", padding=6)
        style.configure("Treeview", rowheight=34, font=(FONT, 10), foreground=TEXT)
        style.configure("Treeview.Heading", font=(FONT, 10, "bold"), foreground=TEXT, background=BG)
        style.map("Treeview", background=[("selected", "#d6e9ff")], foreground=[("selected", INK)])

        header = tk.Frame(root, bg=INK, padx=26, pady=17)
        header.pack(fill="x")
        label(header, "PortLink", "white", 17, True).pack(side="left")
        label(header, "   /   TCP 端口映射", "#b6d4f5").pack(side="left")
        self.path = label(header, "未连接", "#82e8cc", 10, True)
        self.path.pack(side="right")
        tabs = tk.Frame(root, bg=BG)
        tabs.pack(fill="x", padx=24, pady=16)
        self.tabs = []
        for key, title in [("A", "A   使用远端服务"), ("B", "B   共享本机端口")]:
            tab = tk.Radiobutton(tabs, text=title, variable=self.role, value=key, indicatoron=False,
                                 command=self.switch, selectcolor="#dceaff", bg="white", fg=INK,
                                 disabledforeground=MUTED, font=(FONT, 11, "bold"), relief="flat",
                                 offrelief="flat", bd=0, pady=10, cursor="hand2")
            tab.pack(side="left", expand=True, fill="x")
            self.tabs.append(tab)
        footer = tk.Frame(root, bg=BG, padx=25, pady=14)
        footer.pack(side="bottom", fill="x")
        self.status = label(footer, "", MUTED)
        self.status.configure(wraplength=630, justify="left")
        self.status.pack(fill="x")
        body = tk.Frame(root, bg="white", padx=22, pady=18)
        body.pack(fill="both", expand=True, padx=24)
        self.pages = {name: tk.Frame(body, bg="white") for name in ("A", "B")}
        self.receive_page(self.pages["A"])
        self.share_page(self.pages["B"])
        self.switch()
        root.update_idletasks()
        root.minsize(max(700, root.winfo_reqwidth()), root.winfo_reqheight() + 22)
        self.poll()

    def receive_page(self, page):
        label(page, "1    连接 B", INK, 12, True).pack(anchor="w")
        label(page, "先在 B 开始共享，再把配对码粘贴到这里。", MUTED).pack(anchor="w", pady=(4, 0))
        line = row(page)
        self.connect = button(line, "连接 B", self.start)
        self.connect.pack(side="right", padx=(10, 0))
        self.pair_entry = ttk.Entry(line, textvariable=self.pair, show="•", width=34)
        self.pair_entry.pack(fill="x", expand=True, side="left")
        label(page, "2    添加映射", INK, 12, True).pack(anchor="w", pady=(22, 0))
        line = row(page)
        label(line, "B 服务端口").pack(side="left")
        self.combo = ttk.Combobox(line, width=8, textvariable=self.remote, state="disabled")
        self.combo.pack(side="left", padx=(8, 16))
        self.combo.bind("<<ComboboxSelected>>", lambda event: self.local.set(self.remote.get()))
        label(line, "→    A 本地端口").pack(side="left")
        ttk.Entry(line, width=9, textvariable=self.local).pack(side="left", padx=8)
        self.add = button(line, "添加映射", self.add_rule, TEAL)
        self.add.pack(side="right")
        self.add.config(state="disabled")
        line = row(page, 18)
        self.table = ttk.Treeview(line, columns=("local", "remote", "state"), show="headings",
                                  height=4, selectmode="browse")
        for key, title, width in [("local", "A 访问地址", 200), ("remote", "B 服务地址", 200), ("state", "状态", 90)]:
            self.table.heading(key, text=title)
            self.table.column(key, width=width, anchor="center")
        scroll = ttk.Scrollbar(line, command=self.table.yview)
        scroll.pack(side="right", fill="y")
        self.table.configure(yscrollcommand=scroll.set)
        self.table.pack(side="left", expand=True, fill="x")
        line = row(page)
        button(line, "复制 A 地址", self.copy_address, INK).pack(side="left")
        button(line, "停止所选映射", self.remove_rule, RED).pack(side="right")

    def share_page(self, page):
        label(page, "1    允许 A 访问哪些 TCP 端口？", INK, 12, True).pack(anchor="w")
        label(page, "填写正在本机运行的服务端口。多个端口用逗号隔开，例如 8080,3000。", MUTED).pack(anchor="w", pady=(6, 0))
        line = row(page)
        self.share = button(line, "开始共享", self.start, TEAL)
        self.share.pack(side="right", padx=(10, 0))
        self.ports_entry = ttk.Entry(line, textvariable=self.ports)
        self.ports_entry.pack(side="left", expand=True, fill="x")
        label(page, "2    把配对码发给 A", INK, 12, True).pack(anchor="w", pady=(26, 0))
        label(page, "配对码包含连接信息和访问凭证。仅通过可信渠道发送给自己的设备。", MUTED).pack(anchor="w", pady=(6, 0))
        line = row(page)
        self.copy = button(line, "复制配对码", self.copy_code)
        self.copy.pack(side="right")
        self.copy.configure(state="disabled")
        self.code_hint = label(line, "开始共享后会生成新的配对码。", TEAL, 10, True)
        self.code_hint.pack(side="left", pady=6)
        info = tk.Frame(page, bg=BG, padx=16, pady=12)
        info.pack(fill="x", pady=(24, 0))
        label(info, "共享范围", INK, 10, True).pack(anchor="w")
        for line in ["仅连接本机 127.0.0.1 上列出的端口，同一时间只允许一台 A 连接。",
                     "保持窗口运行。停止共享或关闭窗口后，配对码失效，现有连接断开。"]:
            label(info, line, MUTED).pack(anchor="w", pady=(5, 0))

    def message(self, text, color=MUTED):
        self.status.configure(text=text, fg=color)

    def switch(self):
        for name, page in self.pages.items():
            if name == self.role.get():
                page.pack(fill="both", expand=True)
            else:
                page.pack_forget()
        self.message("A 仅监听 127.0.0.1，映射地址只能在本机使用。" if self.role.get() == "A"
                     else "请保留原服务的登录验证。共享期间可最小化窗口。")

    def start(self):
        try:
            role = self.role.get()
            settings = parse_code(self.pair.get()) if role == "A" else port_list(self.ports.get())
        except ValueError as error:
            self.message(str(error), RED)
            return
        self.session = Session(role, settings)
        for tab in self.tabs:
            tab.config(state="disabled")
        for field in (self.pair_entry, self.ports_entry):
            field.config(state="disabled")
        if role == "A":
            self.connect.config(text="断开连接", command=self.stop, bg=RED)
            self.message("正在连接 B，请保持 B 在线。")
        else:
            self.share.config(text="停止共享", command=self.stop, bg=RED)
            self.message("正在连接公共中继，准备生成配对码…")
        self.path.config(text="正在连接")
        self.session.start()

    def stop(self):
        self.connect.config(state="disabled")
        self.share.config(state="disabled")
        self.add.config(state="disabled")
        self.copy.config(state="disabled")
        self.message("正在停止…")
        self.session.commands.put(("stop", ()))

    def reset(self):
        if self.status["text"] == "正在停止…":
            self.message("已停止。")
        self.session = None
        self.code = ""
        self.path.config(text="未连接")
        self.code_hint.config(text="开始共享后会生成新的配对码。")
        self.copy.config(state="disabled")
        self.connect.config(text="连接 B", command=self.start, bg=BLUE, state="normal")
        self.share.config(text="开始共享", command=self.start, bg=TEAL, state="normal")
        for field in (*self.tabs, self.pair_entry, self.ports_entry):
            field.config(state="normal")
        self.add.config(state="disabled")
        self.combo.config(state="disabled", values=())
        self.remote.set("")
        self.local.set("")
        self.table.delete(*self.table.get_children())

    def add_rule(self):
        try:
            ports = port_number(self.local.get()), port_number(self.remote.get())
        except ValueError as error:
            self.message(str(error), RED)
            return
        self.session.commands.put(("add", ports))

    def remove_rule(self):
        if self.table.selection():
            local = int(self.table.selection()[0])
            self.table.selection_remove(str(local))
            self.session.commands.put(("remove", (local,)))
        else:
            self.message("先在列表中选中一条映射。")

    def copy_code(self):
        self.root.clipboard_clear()
        self.root.clipboard_append(self.code)
        self.message("已复制完整配对码。请粘贴到 A，勿向他人分享。", TEAL)

    def copy_address(self):
        if not self.table.selection():
            self.message("先在列表中选中一条映射。")
            return
        address = f"{LOCAL}:{self.table.selection()[0]}"
        self.root.clipboard_clear()
        self.root.clipboard_append(address)
        self.message(f"已复制 {address}", TEAL)

    def poll(self):
        while self.session:
            try:
                name, value = self.session.events.get_nowait()
            except queue.Empty:
                break
            if name == "code":
                self.code = value
                self.path.config(text="共享中")
                self.code_hint.config(text="配对码已就绪。")
                self.copy.config(state="normal")
                if parse_code(value)[0].relay_url():
                    self.message("共享中，可复制配对码。停止共享后此码失效。", TEAL)
                else:
                    self.message("暂未接通中继。可尝试直连，异地建议等待中继就绪后再复制配对码。", RED)
            elif name == "relay":
                self.code = value
                self.message("中继已就绪。若还未连接，请重新复制配对码给 A。", TEAL)
            elif name == "ready":
                self.combo.config(state="readonly", values=value)
                self.combo.current(0)
                self.local.set(str(value[0]))
                self.add.config(state="normal")
                self.message("已连接 B。选择 B 服务端口，填写 A 空闲端口，然后添加映射。", TEAL)
            elif name == "path":
                self.path.config(text=value)
            elif name == "added":
                local, remote = value
                self.table.insert("", "end", iid=str(local), values=(f"{LOCAL}:{local}", f"{LOCAL}:{remote}", "监听中"))
                self.table.selection_set(str(local))
                self.table.see(str(local))
                self.message(f"请在 A 的客户端中访问 {LOCAL}:{local}。", TEAL)
            elif name == "removed":
                self.table.delete(str(value))
                if self.status["text"] != "正在停止…":
                    self.message(f"已停止本地端口 {value} 的映射。")
            elif name == "error":
                self.message(value, RED)
            elif name == "status":
                if self.code and value.startswith("A "):
                    self.code_hint.config(text=value)
                self.message(value)
            elif name == "done":
                self.reset()
        if self.closing and not self.session:
            self.root.destroy()
        else:
            self.root.after(80, self.poll)

    def exit(self):
        self.closing = True
        if self.session:
            self.stop()


if __name__ == "__main__":
    ctypes.windll.user32.SetProcessDPIAware()
    App(tk.Tk()).root.mainloop()
