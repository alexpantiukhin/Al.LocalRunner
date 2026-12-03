import subprocess
import sys


def main() -> int:
    count = int(sys.argv[1])
    command = sys.argv[2:]
    for i in range(1, count + 1):
        print(f"=== run {i} of {count} ===", flush=True)
        code = subprocess.call(command)
        if code != 0:
            print(f"=== failed on run {i} of {count} (exit {code}) ===", flush=True)
            return code
    print(f"=== all {count} runs passed ===", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
