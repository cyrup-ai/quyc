#!/usr/bin/env python3
"""
Http3 to Quyc Renaming Script

Renames all Http3 references to Quyc in the codebase while preserving
actual HTTP/3 protocol implementations.
"""

import os
import re
import glob
import argparse
import shutil
from pathlib import Path
from typing import List, Tuple


def get_replacement_patterns() -> List[Tuple[str, str]]:
    """Define all text replacement patterns."""
    return [
        # Struct and type names
        (r'\bHttp3Builder\b', 'QuycBuilder'),
        (r'\bpub struct Http3\b', 'pub struct Quyc'),
        (r'\bimpl Http3\b', 'impl Quyc'),
        
        # Static method calls
        (r'\bHttp3::', 'Quyc::'),
        
        # Import statements
        (r'\buse quyc::Http3\b', 'use quyc::Quyc'),
        (r'\buse.*Http3([^:])', r'use quyc::Quyc\1'),
        
        # Documentation and comments
        (r'/// Main Http3 entry point', '/// Main Quyc entry point'),
        (r'Main Http3 builder', 'Main Quyc builder'),
        (r'\bHttp3 builder\b', 'Quyc builder'),
        (r'`Http3Builder`', '`QuycBuilder`'),
        (r'`Http3::', '`Quyc::'),
        (r'"Http3::', '"Quyc::'),
        
        # Variable names and examples
        (r'\bhttp3_builder\b', 'quyc_builder'),
        (r'\bHttp3\s+builder', 'Quyc builder'),
    ]


def should_skip_file(file_path: str) -> bool:
    """Check if file should be skipped from processing."""
    skip_patterns = [
        'target/',
        '.git/',
        '__pycache__/',
        '.pytest_cache/',
        'node_modules/',
        '.DS_Store',
        'rename_http3_to_quyc.py',  # Don't modify this script
    ]
    
    return any(pattern in file_path for pattern in skip_patterns)


def should_preserve_content(line: str) -> bool:
    """Check if line contains actual HTTP/3 protocol code that shouldn't be renamed."""
    preserve_patterns = [
        r'h3::', # HTTP/3 module references
        r'quiche::', # QUIC implementation
        r'HTTP/3', # Protocol name in comments
        r'http3\.', # Protocol references
        r'\.h3', # File extensions or module paths
        r'/h3/', # Directory paths
        r'h3_', # Function prefixes for HTTP/3 specific code
    ]
    
    return any(re.search(pattern, line, re.IGNORECASE) for pattern in preserve_patterns)


def process_file(file_path: str, replacements: List[Tuple[str, str]], dry_run: bool = False) -> int:
    """Process a single file and apply replacements."""
    try:
        with open(file_path, 'r', encoding='utf-8') as f:
            content = f.read()
        
        original_content = content
        changes_made = 0
        
        for pattern, replacement in replacements:
            # Process line by line for preserve_content check
            lines = content.split('\n')
            new_lines = []
            
            for line in lines:
                if should_preserve_content(line):
                    new_lines.append(line)
                else:
                    new_line = re.sub(pattern, replacement, line)
                    if new_line != line:
                        changes_made += 1
                        if dry_run:
                            print(f"  - {line.strip()}")
                            print(f"  + {new_line.strip()}")
                    new_lines.append(new_line)
            
            content = '\n'.join(new_lines)
        
        if content != original_content and not dry_run:
            # Create backup
            backup_path = f"{file_path}.backup"
            shutil.copy2(file_path, backup_path)
            
            # Write modified content
            with open(file_path, 'w', encoding='utf-8') as f:
                f.write(content)
        
        if changes_made > 0:
            status = "[DRY-RUN]" if dry_run else "[MODIFIED]"
            print(f"{status} {file_path} ({changes_made} changes)")
        
        return changes_made
    
    except Exception as e:
        print(f"❌ Error processing {file_path}: {e}")
        return 0


def find_files_to_rename() -> List[Tuple[str, str]]:
    """Find files that should be renamed."""
    files_to_rename = []
    
    for file_path in glob.glob('**/*', recursive=True):
        if should_skip_file(file_path):
            continue
            
        if 'http3' in Path(file_path).name.lower():
            new_name = re.sub(r'http3', 'quyc', Path(file_path).name, flags=re.IGNORECASE)
            new_path = str(Path(file_path).parent / new_name)
            files_to_rename.append((file_path, new_path))
    
    return files_to_rename


def rename_files(files_to_rename: List[Tuple[str, str]], dry_run: bool = False) -> int:
    """Rename files that contain 'http3' in their names."""
    renamed_count = 0
    
    for old_path, new_path in files_to_rename:
        if dry_run:
            print(f"[DRY-RUN] Would rename: {old_path} → {new_path}")
        else:
            try:
                os.rename(old_path, new_path)
                print(f"[RENAMED] {old_path} → {new_path}")
                renamed_count += 1
            except Exception as e:
                print(f"❌ Error renaming {old_path}: {e}")
    
    return renamed_count


def find_rust_files() -> List[str]:
    """Find all Rust source files."""
    rust_files = []
    
    for pattern in ['**/*.rs', '**/*.toml', '**/*.md']:
        for file_path in glob.glob(pattern, recursive=True):
            if not should_skip_file(file_path):
                rust_files.append(file_path)
    
    return sorted(rust_files)


def main():
    parser = argparse.ArgumentParser(description='Rename Http3 to Quyc in codebase')
    parser.add_argument('--dry-run', action='store_true', 
                       help='Preview changes without modifying files')
    parser.add_argument('--files-only', action='store_true',
                       help='Only rename files, skip content changes')
    parser.add_argument('--content-only', action='store_true', 
                       help='Only change content, skip file renames')
    
    args = parser.parse_args()
    
    print("🔄 Http3 → Quyc Renaming Script")
    print("=" * 40)
    
    if args.dry_run:
        print("🔍 DRY-RUN MODE: No files will be modified\n")
    
    total_changes = 0
    total_files_changed = 0
    
    # Process file content
    if not args.files_only:
        print("📝 Processing file content...")
        replacements = get_replacement_patterns()
        rust_files = find_rust_files()
        
        print(f"Found {len(rust_files)} files to process")
        
        for file_path in rust_files:
            changes = process_file(file_path, replacements, args.dry_run)
            if changes > 0:
                total_changes += changes
                total_files_changed += 1
        
        print(f"\n📊 Content changes: {total_changes} replacements in {total_files_changed} files")
    
    # Rename files
    if not args.content_only:
        print("\n📁 Checking for files to rename...")
        files_to_rename = find_files_to_rename()
        
        if files_to_rename:
            renamed_count = rename_files(files_to_rename, args.dry_run)
            print(f"📊 File renames: {renamed_count} files")
        else:
            print("📊 No files need renaming")
    
    print("\n" + "=" * 40)
    
    if args.dry_run:
        print("🔍 DRY-RUN COMPLETE - No changes made")
        print("Run without --dry-run to apply changes")
    else:
        print("✅ RENAMING COMPLETE!")
        print("\nNext steps:")
        print("1. cargo check --workspace")
        print("2. cargo test")
        print("3. If issues: git reset --hard HEAD~1")
        
        if total_files_changed > 0 or files_to_rename:
            print("\n💾 Backup files created with .backup extension")


if __name__ == '__main__':
    main()