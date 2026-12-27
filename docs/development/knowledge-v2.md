# 0.2 公共知识资料与使用边界

本页记录新增联系的来源初核与解释边界，核对日期为 2026-12-27。所有例题、提示和解释均自行编写，下面的网页用于核对内容，不随程序抓取或复制。问星图不把学生的问答提交给这些网站。资料核对和开发回放无法代替教师审读。

定义和评估分别见[学习模块](../../crates/wxt-learning/README.md)、[启用的邀请](../../crates/wxt-learning/src/discovery/bridges.rs)和[教学样卡](../design/v0.2/knowledge.md)。对比“能不能答”“是否有学生证据”“现在是否该邀”时，要分别做判断。第一版的四组继续使用原主题标识。

## 第一批

蓝天与晚霞、影长与相似三角形、月相与月食、蒸发与盐度沿用[资料初核](../design/v0.2/knowledge.md)中逐项列出的资料。给学生讲解时只在原题需要时调用相应知识。讨论影长必须明确光源和地面条件，讨论月相不能用地影解释普通月牙。内流湖的水量还可能受补给和地下水交换影响。

## 第二批

| 关联 | 可核对的机制与适用边界 |
| --- | --- |
| 植物鲜重与干重 | 亚利桑那州立大学 [What Are Plants Made Of?](https://askabiologist.asu.edu/recipe-plant-growth) 区分水分和干物质来源。干物质中的有机碳与光合作用固定二氧化碳有关，不能把整株鲜重都归给碳。 |
| 铁锈与苹果切面褐变 | 英国皇家化学学会的[铁与锈蚀概念辨析](https://edu.rsc.org/metallic-bonding/iron-a-metal-true-or-false-chemical-misconceptions-ii/1094.article)与缅因大学的[果肉褐变原理](https://extension.umaine.edu/4h/stem-toolkits/fruit-science/)可分别核对普通铁锈形成的水和氧条件、酶与氧参与的常见苹果褐变。只讲机制，不复现资料中的操作。 |
| 心跳与物质运输 | [OpenStax Biology 2e §40.4](https://openstax.org/books/biology-2e/pages/40-4-blood-flow-and-blood-pressure-regulation) 给出心输出量、心率和每搏输出量的关系。血流方向另见 [NHLBI 血液循环说明](https://www.nhlbi.nih.gov/health/heart/blood-flow)，不能把肺静脉中的富氧血误作缺氧血。仅讨论同一时段的平均量，不由数值判断个人健康或安排运动。 |
| 比例尺与距离 | 美国地质调查局 [Map Scales](https://pubs.usgs.gov/fs/2002/0015/report.pdf) 第 1 页对照图上与地面距离。先统一单位，原图整体缩放后其原印数字比例尺不能直接照搬。仅用假想图，不索要地址或规划路线。 |
| 夸张与史料 | 对照李白[《望庐山瀑布水二首》其二](https://zh.wikisource.org/wiki/望廬山瀑布水二首)和美国国家档案馆的[书面材料分析问题](https://www.archives.gov/files/education/lessons/document-analysis/english/analyze-a-written-document-intermediate.pdf)。夸张是对诗句的文学解读，实测高度需其他独立记录。 |
| 敦煌服饰与交通 | 联合国教科文组织的[莫高窟介绍](https://whc.unesco.org/en/list/440/)说明丝路沿线的交流背景。地区交流不能确定具体画中人物的籍贯，推断时还要核对年代、题材和其他史料。 |
| 二分查找与折半 | 美国国家标准与技术研究院的[二分查找条目](https://xlinux.nist.gov/dads/HTML/binarySearch.html)说明有序序列的折半与对数级比较次数。限定每轮比较一个中间元素，区分最坏情况和实际命中。 |
| 汉字编码与字形 | [Unicode 技术导论](https://www.unicode.org/standard/principles.html)中字符解释和字形渲染一节区分字符与字体。只换显示字体通常不改变纯文本字节，富文本保存样式、导出图片要另作讨论。 |

## 后续如何添一组

1. 先写清楚成立条件与不成立的情况，找可直接核对的来源，记录适用范围和日期。重用含义相同的稳定标识，不能把旧标识改给不同命题。
2. 分别为学生与讲解者写提取样本，区分猜测、引用、被提示、冲突和迁移。把原话与老师的解释拼起来不能算学生会了。未知内容暂不推断。
3. 在本地目录中登记成员与关系，给出一个跨情境的题干、两项证据要求和拒绝条件。使用合成问答验收正常触发、缺条件、错时、学生跳过和证据撤回等场景。
4. 变更目录含义和提取结果时同步升级版本、保留旧版本校验及迁移回放。每次发布前复查样本来源、抽取准确性及教学风险。仓库不接受真实学生的记录或自动生成的未核实结论。
