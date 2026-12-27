use super::Entry;

// Deterministic search data. No personal paths are recorded in the previews.
pub(super) fn examples() -> Vec<Entry> {
    let sample = [
        (r"D:\科研项目\实验数据", 0),
        (r"D:\科研项目\实验数据\实验数据汇总.xlsx", 2540214),
        (r"D:\科研项目\论文\图表\图 3  温度曲线.svg", 138216),
        (r"D:\文献\光学\Optics Letters 2026.pdf", 4120142),
        (r"D:\科研项目\论文\实验方案.docx", 824214),
        (r"D:\科研项目\实验数据\实验数据分析.py", 6934),
        (r"D:\科研项目\组会\十二月进展汇报.pptx", 21438743),
        (r"D:\科研项目\实验数据\测量记录 04.csv", 47329),
        (r"D:\文献\待读", 0),
        (r"D:\科研项目\实验数据\样品 A 显微照片.png", 928224),
        (r"D:\科研项目\论文\实验记录.md", 7375),
        (r"D:\工具\Visual Studio Code.lnk", 2231),
        (r"D:\科研项目\论文\参考文献.bib", 12045),
        (r"D:\备份\实验数据归档.zip", 370923430),
        (r"D:\科研项目\组会\会议纪要.docx", 164895),
        (r"D:\科研项目\论文\补充材料.pdf", 4113890),
        (r"D:\文献\导读\Notes.md", 2912),
        (r"D:\科研项目\组会\演示视频.mp4", 43597811),
    ];
    let mut entries: Vec<_> = sample
        .into_iter()
        .enumerate()
        .map(|(i, (p, n))| {
            Entry::new(
                p.into(),
                n == 0,
                134426670000000000 - (i as u64) * (39150000000 + i as u64 * 1030000000),
                n,
            )
        })
        .collect();
    for i in 0..110 {
        entries.push(Entry::new(
            format!(r"D:\科研项目\原始记录\扫描 {i:03}.csv").into(),
            false,
            134420000000000000 - i * 36000000000,
            34214 + i,
        ));
    }
    entries
}
