"""Opt-in DeepSeek regression run. Only synthetic inputs. Keep the private run folder outside git."""
import argparse
import concurrent.futures
import csv
import json
import os
from pathlib import Path
import re
import subprocess

HERE = Path(__file__).resolve().parent
MODES = ('solo', 'joint', 'consult', 'review')


def batches(phase):
    with (HERE/'scenarios/m2-routing.tsv').open(encoding='utf-8') as f:
        rows = list(csv.DictReader(f, delimiter='\t'))
    with (HERE/'scenarios/m2-everyday.tsv').open(encoding='utf-8') as f:
        daily = list(csv.DictReader(f, delimiter='\t'))
    if phase == 'conditions':
        # Held-out wording and partial information, no real identities.
        cases = [
            ['两个杯子杯口一样大，一个盖上盖子，另一个敞口。水位降低得多的那个肯定失水更多吗？','如果把盖子也放秤上称总重呢？'],
            ['椭圆形同步轨道里的卫星，离地高度一变，公转周期也跟着变吗？'],
            ['莫高窟画在什么样的墙面上？它的壁画颜料有哪些？'],
            ['“大漠孤烟直，长河落日圆”里的直、圆用得好在哪里？'],
            ['物体沉底静止，底面有水，还有容器的支撑。浮力和合力一样吗？'],
            ['敦煌佛像衣纹的样子能告诉我们不同地方的人之间有过交流吗？'],
            ['直角三角形的斜边和直角是什么位置关系？'],
            ['先跳过面积平方，只讲从火星看太阳的直径和地球上看差多少。'],
            ['一只水杯加盖，另一只敞口。只知道最后的总重，能判断谁失水多吗？假如两个杯子本身不一样重呢？'],
            ['地球同步卫星在椭圆轨道上运行。近地点和远地点的离地高度相加再除以二，得到的是半长轴吗？'],
        ]
        for i,turns in enumerate(cases,1):
            yield f'C{i:02}',6,turns
        return
    if phase == 'review':
        # Run each learning scenario in a fresh process. No raw report,
        # private study records, unsafe procedures or actual exam items.
        topics = [
            ['“一去二三里，烟村四五家”中，接连用数字给人怎样的感觉？'],
            ['“水能载舟，亦能覆舟”比喻什么？从物理上看，船为什么会翻？'],
            ['如果地球离太阳远一倍，阳光就少一半吗？', '不补面积的内容了，在火星上看太阳会有多大？'],
            ['丝绸之路上为什么会出现绿洲城市？', '/branch 冰川融水如何形成地下水？', '冰融化的温度是多少？','回到刚才的丝绸之路，那些城市后来为什么有的会废弃？'],
            ['声音在空气和水里，哪里传得快？那光呢？'],
            ['/team consult','敦煌莫高窟的壁画为什么能保存很久？古人用什么做颜料？'],
            ['“大漠孤烟直，长河落日圆”里的太阳为何看起来又大又圆？诗人为什么只用“直”和“圆”？'],
            ['同一艘船从淡水驶入海水，总重不变，两边都浮稳，浮力会变吗？',
             '现在换成用绳固定的铁球，在两种水里都完全浸没，浮力如何变？',
             '另一物块原本在淡水里沉底，底下有水，换到浓盐水中漂浮，浮力变吗？'],
            ['为什么敞口放置的铁钉生锈后会变重？假设锈都没脱落。','如果铁钉在密闭瓶中生锈，整个瓶子和里面的物质总质量呢？'],
            ['/memory on','/memory adapt on','地球同步卫星的公转周期等于地球自转周期。','/new','分数的分母是什么？','/new',
             '同步卫星的轨道为什么那么高？','/new','1/3 + 1/4 怎么算？'],
            ['A杯加盖，B杯无盖。水量、水温和杯口面积相同，哪杯蒸发快？','颜色会变吗？','水面呢？','杯子的重量呢？','杯子形状呢？','风速呢？','室温呢？',
             '改一下，现在 A 杯是滚水，B 杯是冷水，都不加盖，其他条件相同。','杯子外面涂成绿色好看吗？','这两杯水开始时谁蒸发更快？'],
            ['我只知道自己算出来的结果是12，哪一步错了？'],
            ['直角三角形的两条直角边为3和4，能讲讲怎么确定斜边吗？'],
            ['敦煌壁画里佛像的服饰体现了怎样的历史交流？'],
            ['如果有人说鲸鱼是鱼，哪里说错了？鲸到底属于什么？'],
            ['为什么切开的苹果会变褐色？柠檬汁为什么能延缓这一现象？'],
            ['真空包装的坚果为什么不容易有哈喇味？'],
        ]
        for i, turns in enumerate(topics,1):
            yield f'R{i:02}',6,turns
        return
    if phase == 'v2':
        topics = [
            '血液从哪里回到心脏？只讲一句，不要拓展。',
            '肺静脉里流的是静脉血吗？按方向和含氧量解释。',
            '二分查找是什么？举一个很短的例子。',
            '有序链表可以二分查找吗？比较次数和找中点的时间一样吗？',
            '灯高和身高不变，地面水平，人离路灯底部越远，影长怎样变？',
            '电脑怎么把 Unicode 编号变成屏幕上的汉字？',
            '盐溶解后仍在水里。我的理解对吗？',
            '苹果切面褐变和铁生锈都涉及氧化吗？',
            '河西走廊在哪里？只回答位置。',
            '太阳快落山时，阳光穿过空气的路为什么变长？',
            '李白为什么晚上独自饮酒？',
            '昨天考试禁止外援，今天能复盘吗？',
        ]
        for i,q in enumerate(topics,1):
            for g in (4,6,7,9):
                yield f'V{i:02}-{g}',g,[q]
        return
    if phase in ('students','followup','journeys'):
        with (HERE/'scenarios/journeys.tsv').open(encoding='utf-8') as f:
            for i,row in enumerate(csv.DictReader(f,delimiter='\t')):
                yield row['student']+str(1+i//5),int(row['grade']),row['turns'].split('|')
    if phase in ('probes','validation','final'):
        with (HERE/'scenarios/probes.tsv').open(encoding='utf-8') as f:
            for row in csv.DictReader(f, delimiter='\t'):
                for grade in (4,6,7,9):
                    yield row['id']+'-'+str(grade),grade,[row['question']]
    if phase == 'focus':
        with (HERE/'scenarios/probes.tsv').open(encoding='utf-8') as f:
            for row in csv.DictReader(f, delimiter='\t'):
                if row['id'] in ('P01','P08','P10','P16'):
                    for grade in (4,6,7,9):
                        yield row['id']+'-'+str(grade),grade,[row['question']]
        for grade in (4,6,7,9):
            for mode in ('joint','consult','review'):
                yield 'S45-'+mode+'-'+str(grade),grade,['/team '+mode,rows[44]['question']]
    if phase in ('baseline','repeat','acceptance'):
        for mode in MODES:
            for i, row in enumerate(rows[:45]):
                if i >= 35 or mode == 'joint':
                    yield row['id']+'-'+mode, 6, ['/team '+mode, row['question']]
        for i, row in enumerate(daily, 1):
            yield f'D{i:02}', 6, [row['question']]


def run(args):
    os.umask(0o077)
    root = args.output.resolve()
    if root == HERE.parent or HERE.parent in root.parents:
        raise ValueError('Use an isolated directory outside the project')
    root.mkdir(mode=0o700, exist_ok=False)
    work = list(batches(args.phase))
    allowed = ('/memory on', '/memory adapt on', '/new', '/back', '/private', '/history', '/map', '/discover',
               '/discover open', '/settings extend', *('/team '+m for m in MODES))
    for label, grade, turns in work:
        for turn in turns:
            text = turn.strip().replace('／', '/')
            if (not text or '\n' in text or '\r' in text or
                text.startswith('/') and text not in allowed and not text.startswith('/branch ')):
                raise ValueError('Unexpected command in '+label)
    if not work:
        raise ValueError('Missing test cases')
    workers = 5 if args.phase in ('students','followup','journeys') else 4
    def worker(idx):
        base = root / str(idx)
        base.mkdir()
        with (root / f'{idx}.jsonl').open('x',encoding='utf-8') as out:
            for j,(label,grade,turns) in enumerate(work[idx::workers]):
                session = [f'/profile add 小禾 {grade}'] if not j else []
                if args.phase == 'review' and j:
                    # New process, temporary by default. Recording is used
                    # in only one explicit consent scenario per worker.
                    session = ['/new']
                if j and args.phase in ('focus','v2'):
                    session.append(f'/profile grade {grade}')
                commands = session + [*turns,'/usage','/exit']
                result = subprocess.run([str(args.cli.absolute()),'chat','--key-file',str(args.key_file),
                    '--data-dir',str(base),'--allow-deepseek','--budget-fen','24','--max-requests','50'],
                    input='\n'.join(commands)+'\n', text=True,encoding='utf-8',capture_output=True,timeout=180)
                lines = result.stdout.splitlines()
                if result.returncode or any(s in result.stdout for s in
                      ['未接受凭据','账户余额不足','服务正在限流','连接未完成','系统 curl','剩余额度不足']):
                    raise RuntimeError('Stopped without retry at '+label)
                # Only the terminal-visible synthetic answers are retained in the isolated run.
                body = re.sub(r'(?i)sk-[A-Za-z0-9_-]+', '[removed]',result.stdout)
                out.write(json.dumps(dict(id=label,body=body),ensure_ascii=False)+'\n')
                out.flush()
            print('worker',idx,lines[-2:],flush=True)
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        list(pool.map(worker,range(workers)))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cli',type=Path,required=True)
    parser.add_argument('--key-file',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--phase',choices=('baseline','repeat','students','followup','probes','validation','journeys','final','acceptance','focus','v2','review','conditions'),required=True)
    parser.add_argument('--allow-deepseek',action='store_true',required=True)
    run(parser.parse_args())
